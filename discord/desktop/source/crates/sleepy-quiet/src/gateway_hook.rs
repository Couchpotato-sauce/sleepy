//! Swaps every gateway registry handler for a native detour.

use std::{
   ffi::c_void,
   panic::{self, AssertUnwindSafe},
   slice, str,
   sync::OnceLock,
};

use phoenix_hook::image::Image;
use phoenix_sigs::{
   GATEWAY_HANDLER_FIELD, GatewayEvent, HandlerResult, RawStr, registry::GatewayRegistry,
};

use crate::filters::gateway::{self, Action};

/// A handler takes its result buffer first, then the host's own arguments.
/// Forwarding through the caller's buffer means inactive result words are
/// never read as initialized integers.
type SretHandler = unsafe extern "C" fn(
   *mut HandlerResult,
   *mut c_void,
   *const GatewayEvent,
   *mut c_void,
) -> *mut HandlerResult;

struct Gateway {
   registry: &'static GatewayRegistry,
   originals: Vec<SretHandler>,
}

static GATEWAY: OnceLock<Gateway> = OnceLock::new();

/// Points every registry entry at [`detour`], remembering the original handler.
pub fn swap(image: &Image<'static>, registry: &'static GatewayRegistry) -> Result<(), String> {
   let writes = registry
      .iter()
      .flat_map(|(_, entry)| {
         entry.slots.iter().map(|&slot| {
            let slot = slot + GATEWAY_HANDLER_FIELD;
            (slot, detour as *const () as usize)
         })
      })
      .collect::<Vec<_>>();
   let originals = registry
      .iter()
      // SAFETY: the registry walk only accepts entries whose handler starts a
      // function, and every registry handler has this ABI.
      .map(|(_, entry)| unsafe { std::mem::transmute::<usize, SretHandler>(entry.handler) })
      .collect::<Vec<_>>();
   let events = originals.len();
   let expected = registry
      .iter()
      .flat_map(|(_, entry)| entry.slots.iter().map(move |_| entry))
      .collect::<Vec<_>>();
   // Verify every slot before writing. A failed swap must not leave the
   // detour installed with a stale original table.
   for (entry, &(slot, _)) in expected.iter().zip(&writes) {
      match image.read_usize(slot) {
         Some(found) if found == entry.handler => {},
         Some(found) => {
            return Err(format!(
               "{}: the registry slot held {found:#x}, the walk read {:#x}",
               entry.name, entry.handler
            ));
         },
         None => return Err(format!("{}: registry slot is not mapped", entry.name)),
      }
   }
   GATEWAY
      .set(Gateway {
         registry,
         originals,
      })
      .map_err(|_| "the gateway is already hooked".to_owned())?;
   // SAFETY: the slots are handler fields of registry entries in `image`, and
   // the host has not started dispatching while its constructors are pending.
   let previous = unsafe { image.swap_words(&writes) }.map_err(|err| err.to_string())?;
   for (entry, found) in expected.into_iter().zip(previous) {
      if found != entry.handler {
         return Err(format!(
            "{}: the registry slot held {found:#x}, the walk read {:#x}",
            entry.name, entry.handler
         ));
      }
   }
   log::info!("gateway: hooked {events} events");
   Ok(())
}

/// Gateway names are registry identifiers, not arbitrary strings.
const MAX_EVENT_NAME: usize = 128;

/// # Safety
///
/// `raw` describes live UTF-8 bytes owned by the host for the duration of the
/// gateway call.
unsafe fn text(raw: &RawStr, max: usize) -> Option<&str> {
   let addr = raw.ptr as usize;
   if raw.ptr.is_null() || addr < 0x10000 || addr >> 47 != 0 || raw.len > max {
      return None;
   }
   // SAFETY: forwarded from the caller.
   str::from_utf8(unsafe { slice::from_raw_parts(raw.ptr, raw.len) }).ok()
}

/// # Safety
///
/// `raw` describes live bytes owned by the host for the duration of the
/// gateway call.
unsafe fn bytes<'a>(raw: &RawStr, max: usize) -> Option<&'a [u8]> {
   let addr = raw.ptr as usize;
   if raw.ptr.is_null() || addr < 0x10000 || addr >> 47 != 0 || raw.len > max {
      return None;
   }
   // SAFETY: forwarded from the caller.
   Some(unsafe { slice::from_raw_parts(raw.ptr, raw.len) })
}

fn call(
   gateway: &Gateway,
   id: phoenix_sigs::registry::EventId,
   out: *mut HandlerResult,
   store: *mut c_void,
   event: &GatewayEvent,
   ctx: *mut c_void,
) -> *mut HandlerResult {
   // The host handler is foreign code. A panic in it must not unwind across
   // this `extern "C"` detour, and the original must still run at most once.
   let forwarded = panic::catch_unwind(AssertUnwindSafe(|| {
      // SAFETY: forwarded to the registry's own handler, with the same result
      // buffer, store, and context the host passed to the detour.
      unsafe { (gateway.originals[id.index()])(out, store, event, ctx) }
   }));
   if let Ok(ret) = forwarded {
      ret
   } else {
      log::error!("quiet: gateway host handler panicked; returning OK");
      ok(out)
   }
}

/// Returns `OK` in the host's own result buffer without reading it.
fn ok(out: *mut HandlerResult) -> *mut HandlerResult {
   if !out.is_null() {
      // SAFETY: the host passes a writable result buffer.
      unsafe { out.write_unaligned(HandlerResult::OK) };
   }
   out
}

unsafe extern "C" fn detour(
   out: *mut HandlerResult,
   store: *mut c_void,
   event: *const GatewayEvent,
   ctx: *mut c_void,
) -> *mut HandlerResult {
   let Some(gateway) = GATEWAY.get() else {
      return ok(out);
   };
   if event.is_null() {
      return ok(out);
   }
   // SAFETY: the host passes a live event for the duration of the call.
   let event = unsafe { &*event };
   // SAFETY: the event name is live for this dispatch.
   let name = unsafe { text(&event.name, MAX_EVENT_NAME) };
   let Some((id, name)) = name.and_then(|name| Some((gateway.registry.id(name)?, name))) else {
      log::error!("quiet: gateway event without a registry entry, dropped");
      return ok(out);
   };
   if event.data.len > gateway::MAX_GATEWAY_BODY {
      log::warn!(
         "gateway: {name} is {} bytes, above the filter bound; forwarding unchanged",
         event.data.len
      );
   }
   // SAFETY: the event data is live for this dispatch. It is parsed as
   // bytes; invalid UTF-8 makes the JSON parse fail and the event is
   // forwarded unchanged, which is the same fail-closed result as before.
   let Some(data) = (unsafe { bytes(&event.data, gateway::MAX_GATEWAY_BODY) }) else {
      return call(gateway, id, out, store, event, ctx);
   };
   // Only the filter is retried as pass-through on panic. The original must
   // run at most once, even if its unwind ABI changes in a later build.
   let action =
      panic::catch_unwind(AssertUnwindSafe(|| gateway::run(name, data))).unwrap_or_else(|_| {
         log::error!("quiet: gateway filter panicked; forwarding unchanged");
         Action::Keep
      });
   let result = match action {
      Action::Keep => call(gateway, id, out, store, event, ctx),
      Action::Drop => ok(out),
      Action::Replace(json) => {
         let replaced = GatewayEvent {
            data: RawStr {
               ptr: json.as_ptr(),
               len: json.len(),
            },
            ..*event
         };
         call(gateway, id, out, store, &replaced, ctx)
      },
   };
   // The host handler has now built the READY caches; return free arena pages
   // once.
   gateway::trim_after_ready_host(name);
   result
}

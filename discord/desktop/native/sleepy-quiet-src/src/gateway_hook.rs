//! Swaps every gateway registry handler for a native detour.

use std::{
   cell::Cell,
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

thread_local! {
   static IN_HOOK: Cell<bool> = const { Cell::new(false) };
}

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

/// A gateway name or payload larger than this is forwarded unparsed. The
/// filter cap is the same size; checking here skips the UTF-8 scan of a huge
/// host buffer as well.
const MAX_TEXT: usize = 16 << 20;

/// # Safety
///
/// `raw` describes live UTF-8 bytes owned by the host for the duration of the
/// gateway call.
unsafe fn text<'a>(raw: RawStr) -> Option<&'a str> {
   if raw.ptr.is_null() || raw.len > MAX_TEXT {
      return None;
   }
   // SAFETY: forwarded from the caller.
   str::from_utf8(unsafe { slice::from_raw_parts(raw.ptr, raw.len) }).ok()
}

fn call(
   gateway: &Gateway,
   id: phoenix_sigs::registry::EventId,
   out: *mut HandlerResult,
   store: *mut c_void,
   event: &GatewayEvent,
   ctx: *mut c_void,
) -> *mut HandlerResult {
   // SAFETY: forwarded to the registry's own handler, with the same result
   // buffer, store, and context the host passed to the detour.
   unsafe { (gateway.originals[id.index()])(out, store, event, ctx) }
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
   let gateway = GATEWAY
      .get()
      .expect("the slots point here only after GATEWAY is set");
   // SAFETY: `store` is the live `&StoreState` this gateway dispatch received.
   unsafe { crate::staff::apply(store) };
   if event.is_null() {
      return ok(out);
   }
   // SAFETY: the host passes a live event for the duration of the call.
   let event = unsafe { &*event };
   let Some(id) = gateway.registry.id(
      // SAFETY: the event name is a live host string.
      unsafe { text(event.name) }.unwrap_or_default(),
   ) else {
      log::error!("quiet: gateway event without a registry entry, dropped");
      return ok(out);
   };
   if IN_HOOK.get() {
      return call(gateway, id, out, store, event, ctx);
   }
   // SAFETY: the event name is a live host string.
   let Some(name) = (unsafe { text(event.name) }) else {
      return call(gateway, id, out, store, event, ctx);
   };
   // Typing and presence traffic is the bulk of the gateway; do not even
   // validate their payload as UTF-8 when no filter reads it.
   if !gateway::handled(name) {
      return call(gateway, id, out, store, event, ctx);
   }
   // SAFETY: the event data is a live host string.
   let Some(data) = (unsafe { text(event.data) }) else {
      return call(gateway, id, out, store, event, ctx);
   };
   IN_HOOK.set(true);
   let result = panic::catch_unwind(AssertUnwindSafe(|| match gateway::run(name, data) {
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
   }));
   IN_HOOK.set(false);
   if result.is_ok() {
      result.unwrap_or(out)
   } else {
      log::error!("quiet: a gateway filter panicked, {name} went through unmodified");
      call(gateway, id, out, store, event, ctx)
   }
}

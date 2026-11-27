//! Swaps every gateway registry handler for a native detour.

use std::{
   cell::Cell,
   ffi::c_void,
   panic::{self, AssertUnwindSafe},
   slice, str,
   sync::{Mutex, OnceLock, PoisonError},
};

use phoenix_hook::image::Image;
use phoenix_sigs::{
   GATEWAY_HANDLER_FIELD, GatewayEvent, GatewayHandler, HandlerResult, RawStr,
   registry::GatewayRegistry,
};

use crate::filters::gateway::{self, Action};

struct Gateway {
   registry: &'static GatewayRegistry,
   originals: Vec<GatewayHandler>,
}

static GATEWAY: OnceLock<Gateway> = OnceLock::new();
static PENDING: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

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
            crate::mark_patched(slot);
            (slot, detour as *const () as usize)
         })
      })
      .collect::<Vec<_>>();
   let originals = registry
      .iter()
      // SAFETY: the registry walk only accepts entries whose handler starts a
      // function, and every registry handler has this ABI.
      .map(|(_, entry)| unsafe { std::mem::transmute::<usize, GatewayHandler>(entry.handler) })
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

/// # Safety
///
/// `raw` describes live UTF-8 bytes owned by the host for the duration of the
/// gateway call.
unsafe fn text<'a>(raw: RawStr) -> Option<&'a str> {
   if raw.ptr.is_null() {
      return None;
   }
   // SAFETY: forwarded from the caller.
   str::from_utf8(unsafe { slice::from_raw_parts(raw.ptr, raw.len) }).ok()
}

/// Queues a synthetic event. It reaches Phoenix's own handler on the next
/// gateway dispatch, which is the only place with a live store and context.
pub fn enqueue(event: &str, data: String) {
   PENDING
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .push((event.to_owned(), data));
}

fn flush(
   gateway: &Gateway,
   store: *mut c_void,
   ctx: *mut c_void,
   rest: [u64; phoenix_sigs::REST_WORDS],
) {
   let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(PoisonError::into_inner));
   for (name, data) in pending {
      let Some(id) = gateway.registry.id(&name) else {
         continue;
      };
      let event = GatewayEvent {
         name: RawStr {
            ptr: name.as_ptr(),
            len: name.len(),
         },
         data: RawStr {
            ptr: data.as_ptr(),
            len: data.len(),
         },
         rest,
      };
      // SAFETY: the strings live until the call returns, and store/ctx are the
      // live arguments of the dispatch this runs inside.
      if !unsafe { (gateway.originals[id.index()])(store, &raw const event, ctx) }.is_ok() {
         log::warn!("quiet: Phoenix rejected a queued {name}");
      }
   }
}

fn call(
   gateway: &Gateway,
   id: phoenix_sigs::registry::EventId,
   store: *mut c_void,
   event: &GatewayEvent,
   ctx: *mut c_void,
) -> HandlerResult {
   // SAFETY: forwarded to the registry's own handler, with the same store and
   // context the host passed to the detour.
   unsafe { (gateway.originals[id.index()])(store, event, ctx) }
}

unsafe extern "C" fn detour(
   store: *mut c_void,
   event: *const GatewayEvent,
   ctx: *mut c_void,
) -> HandlerResult {
   let gateway = GATEWAY
      .get()
      .expect("the slots point here only after GATEWAY is set");
   // SAFETY: `store` is the live `&StoreState` this gateway dispatch received.
   unsafe { crate::staff::apply(store) };
   // SAFETY: the host passes a live event for the duration of the call.
   let event = unsafe { &*event };
   let Some(id) = gateway.registry.id(
      // SAFETY: the event name is a live host string.
      unsafe { text(event.name) }.unwrap_or_default(),
   ) else {
      log::error!("quiet: gateway event without a registry entry, dropped");
      return HandlerResult::OK;
   };
   if IN_HOOK.get() {
      return call(gateway, id, store, event, ctx);
   }
   flush(gateway, store, ctx, event.rest);
   // SAFETY: name and data are borrowed strings that outlive the call.
   let (Some(name), Some(data)) = (unsafe { text(event.name) }, unsafe { text(event.data) }) else {
      return call(gateway, id, store, event, ctx);
   };
   IN_HOOK.set(true);
   let result = panic::catch_unwind(AssertUnwindSafe(|| match gateway::run(name, data) {
      Action::Keep => call(gateway, id, store, event, ctx),
      Action::Drop => HandlerResult::OK,
      Action::Replace(json) => {
         let replaced = GatewayEvent {
            data: RawStr {
               ptr: json.as_ptr(),
               len: json.len(),
            },
            ..*event
         };
         call(gateway, id, store, &replaced, ctx)
      },
   }));
   IN_HOOK.set(false);
   if let Ok(result) = result {
      result
   } else {
      log::error!("quiet: a gateway filter panicked, {name} went through unmodified");
      call(gateway, id, store, event, ctx)
   }
}

//! Desktop Discord HTTP transport and request/response interception.
//!
//! Desktop Phoenix routes all Discord REST traffic through
//! `libdiscord/crates/http`'s `dyn Transport` (`ReqwestTransport::send(&self,
//! req) -> Pin<Box<dyn Future>>`). [`install`] locates `Transport::send` and
//! the `SendFuture::poll` vtable slots (build-independently via
//! [`DesktopHttpTransport::locate`]). The API client calls `send` directly, so
//! `send` gets an inline jump to its detour with a trampoline back, and the
//! poll slots are swapped with [`Image::swap_words`].
//!
//! Captured session headers stay in memory only and `authorization` is never
//! logged or persisted.

use std::{
   borrow::Cow,
   ffi::c_void,
   panic::{self, AssertUnwindSafe},
   ptr, slice, str,
   sync::{
      Arc, OnceLock,
      atomic::{AtomicPtr, Ordering},
   },
};

use crate::{
   filters::http,
   net::{self, RequestAction},
};
use phoenix_hook::image::Image;
use phoenix_sigs::{
   desktop,
   http::{DesktopHttpTransport, RequestLayout, ResponseLayout},
};

const STANDARD_METHODS: [&str; 10] = [
   "OPTIONS", "GET", "POST", "PUT", "DELETE", "HEAD", "TRACE", "CONNECT", "PATCH", "QUERY",
];

// ---------------------------------------------------------------------------
// ABI mirror of Desktop Phoenix's `libdiscord/crates/http` transport types
// (verified against Windows x86_64 `Discord.exe`). These are Rust layouts, so
// the same rustc and crates lay them out alike on Linux x86_64.
// ---------------------------------------------------------------------------

#[repr(C)]
struct RawVec {
   cap: usize,
   ptr: *mut u8,
   len: usize,
}

#[repr(C)]
struct RawBytesVtable {
   clone: unsafe extern "C" fn(&AtomicPtr<()>, *const u8, usize) -> RawBytes,
   to_vec: unsafe extern "C" fn(*mut (), *const u8, usize) -> RawVec,
   to_mut: unsafe extern "C" fn(*mut (), *const u8, usize) -> RawBytes,
   is_unique: unsafe extern "C" fn(&AtomicPtr<()>) -> bool,
   drop: unsafe extern "C" fn(*mut (), *const u8, usize),
}

#[repr(C)]
struct RawBytes {
   vtable: *const RawBytesVtable,
   ptr: *const u8,
   len: usize,
   data: AtomicPtr<()>,
}

#[repr(C)]
struct RawBody {
   tag: u64,
   bytes: RawBytes,
   _rest: [u64; 2],
}
const _: () = assert!(size_of::<RawBody>() == 0x38);

#[repr(C)]
struct RawMethod {
   bytes: [u8; 24],
}
const _: () = assert!(size_of::<RawMethod>() == 0x18);

#[repr(C)]
struct RawTransportRequest {
   /// Opaque `http::HeaderMap`; the loader never reads it.
   headers: [u8; 0x60],
   body: RawBody,
   url: RawVec,
   _timeout: [u64; 2],
   method: RawMethod,
   _extra: [u64; 3],
}
const _: () = assert!(size_of::<RawTransportRequest>() == 0xF0);

#[repr(C)]
#[derive(Clone, Copy)]
struct RawPinnedFuture {
   data: *mut c_void,
   vtable: *const c_void,
}

#[repr(C)]
struct RawPollResult {
   headers: [u64; 12],
   body: RawVec,
   status: u16,
   _pad: [u8; 6],
}
const _: () = assert!(size_of::<RawPollResult>() == 0x80);

/// The response body enum in a located (newer-build) `poll` result.
#[repr(C)]
struct RawResponseBody {
   tag: u64,
   payload: [usize; 4],
}
const RESPONSE_FULL: u64 = 0;
const RESPONSE_EMPTY: u64 = 2;

impl RawPollResult {
   const PENDING_TAG: u64 = u64::MAX - 1;
   const ERR_TAG: u64 = u64::MAX;

}

// `send` returns its pointer pair (`Pin<Box<dyn Future>>`) in RAX:RDX. `poll`
// returns its result through the caller's sret buffer; the buffer can be larger
// than `RawPollResult` on newer builds, so the detour forwards the caller's own
// instead of a local.
type SendFn = unsafe fn(*const c_void, *mut c_void) -> RawPinnedFuture;
type PollFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
type HostAllocFn = unsafe extern "C" fn(usize, usize) -> *mut u8;
type HostDeallocFn = unsafe extern "C" fn(*mut u8, usize, usize);

struct Installed {
   send: SendFn,
   poll: PollFn,
   request: RequestLayout,
   responses: ResponseLayout,
   host_alloc: Option<HostAllocFn>,
   host_dealloc: Option<HostDeallocFn>,
}

static INSTALLED: OnceLock<Installed> = OnceLock::new();

// ---------------------------------------------------------------------------
// Allocator-isolated `bytes::Bytes` vtable for replaced request bodies.
// ---------------------------------------------------------------------------

static OWNED_BYTES_VTABLE: RawBytesVtable = RawBytesVtable {
   clone: owned_bytes_clone,
   to_vec: owned_bytes_to_vec,
   to_mut: owned_bytes_to_mut,
   is_unique: owned_bytes_is_unique,
   drop: owned_bytes_drop,
};

fn make_owned_bytes(data: Vec<u8>) -> RawBytes {
   let arc = Arc::new(data);
   let ptr = arc.as_ptr();
   let len = arc.len();
   let raw = Arc::into_raw(arc).cast_mut().cast::<()>();
   RawBytes {
      vtable: &raw const OWNED_BYTES_VTABLE,
      ptr,
      len,
      data: AtomicPtr::new(raw),
   }
}

unsafe extern "C" fn owned_bytes_clone(
   data: &AtomicPtr<()>,
   ptr: *const u8,
   len: usize,
) -> RawBytes {
   let raw = data.load(Ordering::Relaxed);
   if !raw.is_null() {
      // SAFETY: `raw` came from `Arc::into_raw` in `make_owned_bytes`.
      unsafe { Arc::increment_strong_count(raw.cast::<Vec<u8>>()) };
   }
   RawBytes {
      vtable: &raw const OWNED_BYTES_VTABLE,
      ptr,
      len,
      data: AtomicPtr::new(raw),
   }
}

unsafe extern "C" fn owned_bytes_to_vec(data: *mut (), ptr: *const u8, len: usize) -> RawVec {
   let out = if len > 0
      && !ptr.is_null()
      && let Some(alloc) = INSTALLED.get().and_then(|inst| inst.host_alloc)
   {
      // SAFETY: allocate using the host's own `__rust_alloc(len, 1)`.
      let dst = unsafe { alloc(len, 1) };
      if dst.is_null() {
         RawVec {
            cap: 0,
            ptr: ptr::null_mut(),
            len: 0,
         }
      } else {
         // SAFETY: `ptr` is valid for `len` bytes and `dst` is freshly
         // allocated.
         unsafe { ptr::copy_nonoverlapping(ptr, dst, len) };
         RawVec {
            cap: len,
            ptr: dst,
            len,
         }
      }
   } else {
      RawVec {
         cap: 0,
         ptr: ptr::null_mut(),
         len: 0,
      }
   };
   // SAFETY: `to_vec` consumes the `Bytes` instance.
   unsafe { owned_bytes_drop(data, ptr, len) };
   out
}

unsafe extern "C" fn owned_bytes_to_mut(data: *mut (), ptr: *const u8, len: usize) -> RawBytes {
   // Fallback: keep our owned bytes intact; callers only invoke `to_mut` if
   // they try to mutate a request body after `send`, which `reqwest` does not.
   RawBytes {
      vtable: &raw const OWNED_BYTES_VTABLE,
      ptr,
      len,
      data: AtomicPtr::new(data),
   }
}

const unsafe extern "C" fn owned_bytes_is_unique(_data: &AtomicPtr<()>) -> bool {
   false
}

unsafe extern "C" fn owned_bytes_drop(data: *mut (), _ptr: *const u8, _len: usize) {
   if !data.is_null() {
      // SAFETY: matches the `Arc::into_raw` / `increment_strong_count` pair.
      drop(unsafe { Arc::from_raw(data.cast::<Vec<u8>>()) });
   }
}

// ---------------------------------------------------------------------------
// Vtable installation & detours
// ---------------------------------------------------------------------------

/// Locates Desktop Phoenix's `ReqwestTransport` and `SendFuture` vtable slots
/// and installs request/response interception.
pub fn install(image: &Image<'static>) {
   let found = match DesktopHttpTransport::locate(image) {
      Ok(found) => found,
      Err(err) => {
         log::warn!("discord desktop: HTTP transport: {err}");
         return;
      },
   };
   // Discord's API client calls `send` directly rather than through the
   // vtable, so `send` is hooked in place and the detour calls the trampoline.
   // It opens with the same register saves and `sub rsp` as a render frame.
   // SAFETY: runs from `prepare` before Discord's own code, and `send_detour`
   // matches `send`'s Rust ABI.
   let pro = desktop::Prologues::of(phoenix_hook::x86::Abi::of(image)).frame;
   // The entry patch makes these text pages private-dirty; the clean-text
   // release must leave them alone.
   crate::mark_patched_range(found.send_fn, pro.len);
   let trampoline = match unsafe {
      image.hook_entry(
         found.send_fn,
         pro.pattern,
         pro.len,
         send_detour as *const () as usize,
      )
   } {
      Ok(trampoline) => trampoline,
      Err(err) => {
         log::warn!("discord desktop: HTTP send not hooked: {err}");
         return;
      },
   };
   // SAFETY: `DesktopHttpTransport::locate` verified every target against
   // `.pdata`, and the trampoline replays `send`'s prologue.
   let installed = Installed {
      send: unsafe { std::mem::transmute::<usize, SendFn>(trampoline) },
      poll: unsafe { std::mem::transmute::<usize, PollFn>(found.poll_fn) },
      request: found.request,
      responses: found.responses.clone().unwrap_or(ResponseLayout::Legacy),
      host_alloc: found
         .host_alloc
         .map(|addr| unsafe { std::mem::transmute::<usize, HostAllocFn>(addr) }),
      host_dealloc: found
         .host_dealloc
         .map(|addr| unsafe { std::mem::transmute::<usize, HostDeallocFn>(addr) }),
   };
   if INSTALLED.set(installed).is_err() {
      return;
   }

   let polls = found
      .poll_slots
      .iter()
      .map(|&slot| {
         crate::mark_patched(slot);
         (slot, poll_detour as *const () as usize)
      })
      .collect::<Vec<_>>();
   // SAFETY: every poll slot is an aligned `.rdata` vtable entry pointing to
   // `poll_fn`, and `poll_detour` matches its Rust ABI.
   match unsafe { image.swap_words(&polls) } {
      Ok(_) => {
         log::info!(
            "discord desktop: hooked HTTP send and {} poll vtable slots",
            found.poll_slots.len(),
         );
      },
      Err(err) => log::error!("discord desktop: failed to hook HTTP transport: {err}"),
   }
}

/// # Safety
///
/// Reads a live `RawVec` (Rust `String`) owned by the host.
unsafe fn read_str(raw: &RawVec) -> Option<&str> {
   if raw.len == 0 {
      return Some("");
   }
   if raw.ptr.is_null() {
      return None;
   }
   // SAFETY: host guarantees valid UTF-8 `String` bytes.
   str::from_utf8(unsafe { slice::from_raw_parts(raw.ptr, raw.len) }).ok()
}

/// # Safety
///
/// Reads a live `RawBytes` owned by the host.
const unsafe fn read_bytes(raw: &RawBytes) -> &[u8] {
   if raw.len == 0 || raw.ptr.is_null() {
      return &[];
   }
   // SAFETY: host guarantees `raw.ptr` is valid for `raw.len` bytes.
   unsafe { slice::from_raw_parts(raw.ptr, raw.len) }
}

/// # Safety
///
/// Reads a live `http::Method` owned by the host.
unsafe fn read_method(raw: &RawMethod) -> Cow<'static, str> {
   let tag = raw.bytes[0];
   if let Some(&name) = STANDARD_METHODS.get(usize::from(tag)) {
      return Cow::Borrowed(name);
   }
   if tag == 10 {
      let len = usize::from(raw.bytes[16]).min(15);
      return Cow::Owned(String::from_utf8_lossy(&raw.bytes[1..=len]).into_owned());
   }
   if tag == 11 {
      let ptr = usize::from_le_bytes(raw.bytes[8..16].try_into().unwrap_or([0; 8])) as *const u8;
      let len = usize::from_le_bytes(raw.bytes[16..24].try_into().unwrap_or([0; 8]));
      if !ptr.is_null() && len <= 64 {
         // SAFETY: `ExtensionAllocated` stores a valid UTF-8 `Box<str>`.
         let bytes = unsafe { slice::from_raw_parts(ptr, len) };
         return Cow::Owned(String::from_utf8_lossy(bytes).into_owned());
      }
   }
   Cow::Borrowed("GET")
}

unsafe fn send_detour(self_ptr: *const c_void, req: *mut c_void) -> RawPinnedFuture {
   let installed = INSTALLED
      .get()
      .expect("send_detour only runs after INSTALLED is set");

   let mut watched = None;

   if !req.is_null()
      && panic::catch_unwind(AssertUnwindSafe(|| {
         let layout = installed.request;
         // SAFETY: `req` is a live owned `TransportRequest` passed by
         // `libdiscord_http`, laid out as `layout` says.
         let base = req.cast::<u8>();
         let body = unsafe { &mut *base.add(layout.body).cast::<RawBody>() };
         let url = unsafe { &mut *base.add(layout.url).cast::<RawVec>() };
         let method = unsafe { &*base.add(layout.method).cast::<RawMethod>() };
         // SAFETY: reading live fields of the request.
         let url_text = unsafe { read_str(url) }.unwrap_or_default();
         let method_text = unsafe { read_method(method) };
         let api = net::api_path(url_text);
         if let Some(path) = api {
            if path.starts_with("/users/@me") {
               log::info!("http {method_text} {path}");
            }
            log::debug!(
               "http {method_text} {}",
               path.split('?').next().unwrap_or(path)
            );
         }
         let body_bytes = if body.tag == 1 {
            // SAFETY: `tag == 1` is `Body::Bytes(RawBytes)`.
            unsafe { read_bytes(&body.bytes) }
         } else {
            &[]
         };

         match http::on_request_url(&method_text, url_text, body_bytes) {
            RequestAction::Pass => {},
            RequestAction::Drop => {
               // Zeroing `url.len` keeps the host's `String` capacity/pointer
               // intact so `Url::parse("")` fails cleanly with zero network I/O
               // and the host drops every owned field with its own allocator.
               url.len = 0;
               return;
            },
            RequestAction::Replace(new_body) => {
               if body.tag == 1 && !body.bytes.vtable.is_null() {
                  let old_vtable = body.bytes.vtable;
                  let old_ptr = body.bytes.ptr;
                  let old_len = body.bytes.len;
                  let old_data = body.bytes.data.load(Ordering::Relaxed);
                  // SAFETY: drops the old `Bytes` via its own vtable.
                  unsafe { ((*old_vtable).drop)(old_data, old_ptr, old_len) };
                  body.bytes = make_owned_bytes(new_body);
               } else if body.tag == 0 {
                  body.tag = 1;
                  body.bytes = make_owned_bytes(new_body);
               }
            },
         }

         watched = net::watch_response(&method_text, url_text);
      }))
      .is_err()
   {
      log::error!("discord desktop: send_detour panicked");
   }

   // SAFETY: forward directly to the original `ReqwestTransport::send`.
   let future = unsafe { (installed.send)(self_ptr, req) };

   if let Some(in_flight) = watched
      && !future.data.is_null()
   {
      net::track_response(future.data.addr(), in_flight);
   }

   future
}

unsafe extern "C" fn poll_detour(
   out: *mut c_void,
   future: *mut c_void,
   cx: *mut c_void,
) -> *mut c_void {
   let installed = INSTALLED
      .get()
      .expect("poll_detour only runs after INSTALLED is set");
   // SAFETY: forward to the original `SendFuture::poll` with the caller's
   // result buffer, which is as large as this build writes.
   unsafe { (installed.poll)(out, future, cx) };

   let layout = installed.responses;
   let tag = unsafe { out.cast::<u64>().read() };
   let (pending, err) = match layout {
      ResponseLayout::Legacy => (RawPollResult::PENDING_TAG, RawPollResult::ERR_TAG),
      ResponseLayout::Located(layout) => (layout.pending, layout.err),
   };
   if tag == pending || tag == err {
      return out;
   }

   let Some(in_flight) = net::take_response(future.addr()) else {
      return out;
   };
   if panic::catch_unwind(AssertUnwindSafe(|| {
      let (status, old_body) = match layout {
         ResponseLayout::Legacy => {
            // SAFETY: the legacy result is a live `RawPollResult`.
            let result = unsafe { &mut *out.cast::<RawPollResult>() };
            let body = if result.body.len == 0 || result.body.ptr.is_null() {
               Vec::new()
            } else {
               // SAFETY: `body` is a live `Vec<u8>`.
               unsafe { slice::from_raw_parts(result.body.ptr, result.body.len) }.to_vec()
            };
            (result.status, body)
         },
         ResponseLayout::Located(layout) => {
            // SAFETY: `layout` was read from this build's `poll`.
            let body = unsafe { &mut *out.cast::<u8>().add(layout.body).cast::<RawResponseBody>() };
            let bytes = match body.tag {
               RESPONSE_FULL => {
                  // SAFETY: a full body's payload is a live `Bytes`.
                  unsafe { read_bytes(&*body.payload.as_ptr().cast::<RawBytes>()) }.to_vec()
               },
               RESPONSE_EMPTY => Vec::new(),
               _ => {
                  // Streamed responses are left alone; the runtime forwards
                  // the stream untouched.
                  return;
               },
            };
            let status = unsafe { out.cast::<u8>().add(layout.status).cast::<u16>().read() };
            (status, bytes)
         },
      };
      let orig_len = old_body.len();
      let (new_status, new_body) = net::run_response_hooks(in_flight, i32::from(status), old_body);
      let new_status = u16::try_from(new_status).unwrap_or(status);
      match layout {
         ResponseLayout::Legacy => {
            // SAFETY: the legacy result is live.
            let result = unsafe { &mut *out.cast::<RawPollResult>() };
            result.status = new_status;
            // SAFETY: `result.body` is an owned host `Vec<u8>`.
            unsafe { replace_host_vec(&mut result.body, orig_len, &new_body, installed) };
         },
         ResponseLayout::Located(layout) => {
            // SAFETY: the located result is live.
            let body = unsafe { &mut *out.cast::<u8>().add(layout.body).cast::<RawResponseBody>() };
            if body.tag == RESPONSE_FULL {
               let old = unsafe { &*body.payload.as_ptr().cast::<RawBytes>() };
               if !old.vtable.is_null() {
                  let vtable = old.vtable;
                  let ptr = old.ptr;
                  let len = old.len;
                  let data = old.data.load(Ordering::Relaxed);
                  // SAFETY: drop the old `Bytes` with its own vtable.
                  unsafe { ((*vtable).drop)(data, ptr, len) };
               }
            }
            if new_body.is_empty() {
               body.tag = RESPONSE_EMPTY;
            } else {
               body.tag = RESPONSE_FULL;
               // SAFETY: the payload is large enough for a `Bytes`.
               unsafe {
                  body
                     .payload
                     .as_mut_ptr()
                     .cast::<RawBytes>()
                     .write(make_owned_bytes(new_body))
               };
            }
            // SAFETY: the status field is a live `u16`.
            unsafe {
               out.cast::<u8>()
                  .add(layout.status)
                  .cast::<u16>()
                  .write(new_status)
            };
         },
      }
   }))
   .is_err()
   {
      log::error!("discord desktop: poll_detour panicked");
   }

   out
}

/// Replaces `vec`'s contents with `new_body` while staying 100% compatible
/// with `Discord.exe`'s custom `#[global_allocator]`.
///
/// # Safety
///
/// `vec` is an owned host `Vec<u8>`.
unsafe fn replace_host_vec(
   vec: &mut RawVec,
   orig_len: usize,
   new_body: &[u8],
   installed: &Installed,
) {
   // Fast path: unchanged length and identical bytes.
   if new_body.len() == orig_len
      && (orig_len == 0
         || (!vec.ptr.is_null()
            // SAFETY: `vec.ptr` is valid for `orig_len` bytes.
            && unsafe { slice::from_raw_parts(vec.ptr, orig_len) } == new_body))
   {
      return;
   }
   // Fits inside existing host capacity: overwrite in place with zero
   // alloc/dealloc.
   if new_body.len() <= vec.cap && !vec.ptr.is_null() {
      // SAFETY: `vec.ptr` has capacity >= `new_body.len()`.
      unsafe { ptr::copy_nonoverlapping(new_body.as_ptr(), vec.ptr, new_body.len()) };
      vec.len = new_body.len();
      return;
   }
   // Needs growth: use the host's own `__rust_alloc` and `__rust_dealloc`.
   let (Some(alloc), Some(dealloc)) = (installed.host_alloc, installed.host_dealloc) else {
      log::warn!("discord onResponse: cannot grow response body without host allocator");
      return;
   };
   let new_len = new_body.len();
   // SAFETY: calls host's `__rust_alloc(new_len, 1)`.
   let new_ptr = unsafe { alloc(new_len, 1) };
   if new_ptr.is_null() {
      return;
   }
   // SAFETY: copies `new_len` bytes into freshly allocated host buffer.
   unsafe { ptr::copy_nonoverlapping(new_body.as_ptr(), new_ptr, new_len) };
   if vec.cap > 0 && !vec.ptr.is_null() {
      // SAFETY: frees old host buffer via host's `__rust_dealloc(ptr, cap, 1)`.
      unsafe { dealloc(vec.ptr, vec.cap, 1) };
   }
   vec.cap = new_len;
   vec.ptr = new_ptr;
   vec.len = new_len;
}

// ---------------------------------------------------------------------------
// High-level session capture, hook dispatch & `phoenix.discord.*` transport
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn owned_bytes_clone_and_drop_roundtrip() {
      let raw = make_owned_bytes(b"hello sleepy".to_vec());
      assert_eq!(raw.len, 12);
      // SAFETY: testing our own vtable clone + double drop.
      unsafe {
         let cloned = ((*raw.vtable).clone)(&raw.data, raw.ptr, raw.len);
         assert_eq!(read_bytes(&cloned), b"hello sleepy");
         ((*raw.vtable).drop)(raw.data.load(Ordering::Relaxed), raw.ptr, raw.len);
         ((*cloned.vtable).drop)(cloned.data.load(Ordering::Relaxed), cloned.ptr, cloned.len);
      }
   }
}

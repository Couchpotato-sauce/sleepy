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
//! Only a poll result whose layout the locator decoded is read. Every field is
//! read through its own pointer, after its tag, so an inactive enum payload is
//! never assumed initialized. The hook does not read request headers.

use std::{
   ffi::c_void,
   panic::{self, AssertUnwindSafe},
   ptr, slice, str,
   sync::{
      Arc, OnceLock,
      atomic::{AtomicBool, AtomicPtr, Ordering},
   },
};

use crate::{
   filters::http,
   net::{self, RequestAction},
};
use phoenix_hook::image::Image;
use phoenix_sigs::{
   desktop,
   http::{RequestLayout, ResultLayout},
};

const STANDARD_METHODS: [&str; 10] = [
   "OPTIONS", "GET", "POST", "PUT", "DELETE", "HEAD", "TRACE", "CONNECT", "PATCH", "QUERY",
];

/// The request body enum's `Empty` variant.
const REQUEST_BODY_EMPTY: u64 = 0;
/// The request body enum's `Bytes` variant.
const REQUEST_BODY_BYTES: u64 = 1;
/// The response body enum's `Full(Bytes)` variant.
const RESPONSE_FULL: u64 = 0;

// ---------------------------------------------------------------------------
// ABI mirror of Desktop Phoenix's `libdiscord/crates/http` transport types
// (verified against the 2233 build). These are Rust layouts, so the same rustc
// and crates lay them out alike on Linux x86_64.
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
#[derive(Clone, Copy)]
struct RawPinnedFuture {
   data: *mut c_void,
   vtable: *const c_void,
}

/// `send` returns its pointer pair (`Pin<Box<dyn Future>>`) in RAX:RDX. `poll`
/// returns its result through the caller's sret buffer; the buffer can be
/// larger than the located fields, so the detour forwards the caller's own.
type SendFn = unsafe fn(*const c_void, *mut c_void) -> RawPinnedFuture;
type PollFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
type HostAllocFn = unsafe extern "C" fn(usize, usize) -> *mut u8;

struct Installed {
   send: SendFn,
   poll: PollFn,
   request: RequestLayout,
   /// `None` when the locator could not prove the poll result layout; the send
   /// hook then filters requests only.
   responses: Option<ResultLayout>,
   /// Replacement bodies need a host-allocated `Vec` for `Bytes::to_vec`.
   host_alloc: Option<HostAllocFn>,
}

static INSTALLED: OnceLock<Installed> = OnceLock::new();
static RESPONSES_READY: AtomicBool = AtomicBool::new(false);
static NO_ALLOCATOR_LOGGED: AtomicBool = AtomicBool::new(false);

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

fn dangling_vec() -> RawVec {
   RawVec {
      cap: 0,
      ptr: ptr::NonNull::<u8>::dangling().as_ptr(),
      len: 0,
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
         dangling_vec()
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
      dangling_vec()
   };
   // SAFETY: `to_vec` consumes the `Bytes` instance.
   unsafe { owned_bytes_drop(data, ptr, len) };
   out
}

unsafe extern "C" fn owned_bytes_to_mut(_data: *mut (), _ptr: *const u8, _len: usize) -> RawBytes {
   // The real vtable slot returns a `BytesMut`, whose four-field layout is
   // not the `Bytes` layout; returning the input would hand the caller a
   // wild value. `is_unique` answers false, so `Bytes::try_into_mut` never
   // reaches this slot; abort loudly if some other caller does.
   log::error!("discord desktop: a host caller demanded a mutable Bytes; aborting");
   std::process::abort();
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
   let found = match crate::locs::http_transport(image) {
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
   // An unprovable poll layout is not read: the request fields are
   // different code, but the result buffer has no verified shape.
   let responses = found.responses.as_ref().ok().copied();
   let poll_fn = found.poll_fn;
   let request = found.request;
   let host_alloc = found.host_alloc.map(|addr| {
      // SAFETY: the locator verified the host allocator's signature.
      unsafe { std::mem::transmute::<usize, HostAllocFn>(addr) }
   });
   // SAFETY: the transport locator verified the prologue, and this runs from
   // the constructor before Discord's threads. `INSTALLED` is published before
   // the entry jump, so the detour never sees a missing original.
   let hooked = unsafe {
      image.hook_entry_with(
         found.send_fn,
         pro.pattern,
         pro.len,
         send_detour as *const () as usize,
         |trampoline| {
            let installed = Installed {
               // SAFETY: the trampoline has `send`'s ABI.
               send: std::mem::transmute::<usize, SendFn>(trampoline),
               // SAFETY: the locator verified `poll_fn`.
               poll: std::mem::transmute::<usize, PollFn>(poll_fn),
               request,
               responses,
               host_alloc,
            };
            let _ = INSTALLED.set(installed);
         },
      )
   };
   if let Err(err) = hooked {
      log::warn!("discord desktop: HTTP send not hooked: {err}");
      return;
   }
   if INSTALLED.get().is_none() {
      log::warn!("discord desktop: HTTP send hook lost its original");
      return;
   }
   if responses.is_none() {
      log::warn!(
         "discord desktop: the poll result layout is unknown; requests are filtered, responses are not"
      );
      return;
   }

   if found
      .poll_slots
      .iter()
      .any(|&slot| image.read_usize(slot) != Some(found.poll_fn))
   {
      log::warn!(
         "discord desktop: the poll slots no longer hold poll_fn; responses stay unfiltered"
      );
      return;
   }
   let polls = found
      .poll_slots
      .iter()
      .map(|&slot| (slot, poll_detour as *const () as usize))
      .collect::<Vec<_>>();
   // SAFETY: every poll slot is an aligned `.rdata` vtable entry pointing to
   // `poll_fn`, and `poll_detour` matches its Rust ABI.
   match unsafe { image.swap_words(&polls) } {
      Ok(_) => {
         RESPONSES_READY.store(host_alloc.is_some(), Ordering::Release);
         log::info!(
            "discord desktop: hooked HTTP send and {} poll vtable slots; host allocator {}",
            found.poll_slots.len(),
            if host_alloc.is_some() {
               "ready"
            } else {
               "missing"
            },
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
   if raw.ptr.is_null() || (raw.ptr as usize) < 0x10000 || raw.len > raw.cap || raw.len > 64 << 10 {
      return None;
   }
   // SAFETY: host guarantees valid UTF-8 `String` bytes.
   str::from_utf8(unsafe { slice::from_raw_parts(raw.ptr, raw.len) }).ok()
}

/// # Safety
///
/// `ptr` is a live host buffer of `len` bytes for the returned lifetime.
unsafe fn read_bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
   if len == 0 || len > http::MAX_RESPONSE_BODY || (ptr as usize) < 0x10000 {
      return &[];
   }
   // SAFETY: host guarantees the buffer is valid for `len` bytes.
   unsafe { slice::from_raw_parts(ptr, len) }
}

/// # Safety
///
/// `raw` points at a live `http::Method` owned by the host.
unsafe fn read_method(raw: *const u8) -> &'static str {
   // No filter needs an extension method. Do not read its payload or treat
   // an unknown tag as GET.
   if raw.is_null() || (raw as usize) < 0x10000 {
      return "";
   }
   // SAFETY: the caller guarantees a live `http::Method`.
   let tag = unsafe { raw.read() };
   STANDARD_METHODS.get(usize::from(tag)).copied().unwrap_or_default()
}

/// Drops the `Bytes` payload at `body + 8` through its own vtable.
///
/// # Safety
///
/// `body` points at a live body whose tag is the `Bytes` or `Full` variant.
unsafe fn drop_bytes(body: *mut u8) {
   // SAFETY: the payload is a live `Bytes`.
   let old = unsafe { body.add(8).cast::<RawBytes>().read_unaligned() };
   if !old.vtable.is_null() {
      // SAFETY: forwards the live `Bytes` fields to its drop slot.
      unsafe { ((*old.vtable).drop)(old.data.load(Ordering::Relaxed), old.ptr, old.len) };
   }
}

unsafe fn send_detour(self_ptr: *const c_void, req: *mut c_void) -> RawPinnedFuture {
   let installed = INSTALLED
      .get()
      .expect("send_detour only runs after INSTALLED is set");

   let track = RESPONSES_READY.load(Ordering::Acquire);
   let mut watched = None;

   if !req.is_null()
      && panic::catch_unwind(AssertUnwindSafe(|| {
         let layout = installed.request;
         let base = req.cast::<u8>();
         // SAFETY: `req` is a live request; the URL field is a live String.
         let url = unsafe { &mut *base.add(layout.url).cast::<RawVec>() };
         // SAFETY: reading the live Method's tag first, then its variant.
         let method_text = unsafe { read_method(base.add(layout.method)) };
         // SAFETY: `url` points at the live String checked above.
         let Some(url_text) = (unsafe { read_str(url) }) else { return; };
         // SAFETY: `req` is a live request; the body field is inside it.
         let body = unsafe { base.add(layout.body) };
         // SAFETY: the body enum's tag is a live u64.
         let body_tag = unsafe { body.cast::<u64>().read_unaligned() };
         let body_bytes = if body_tag == REQUEST_BODY_BYTES {
            // SAFETY: the Bytes follows the tag and is live.
            let bytes = unsafe { body.add(8).cast::<RawBytes>().read_unaligned() };
            // SAFETY: the Bytes fields point at its live payload.
            unsafe { read_bytes(bytes.ptr, bytes.len) }
         } else {
            &[]
         };

         match http::on_request_url(method_text, url_text, body_bytes) {
            RequestAction::Pass => {},
            RequestAction::Drop => {
               // Zeroing `url.len` keeps the host's `String` capacity/pointer
               // intact so `Url::parse("")` fails cleanly with zero network I/O
               // and the host drops every owned field with its own allocator.
               url.len = 0;
               return;
            },
            RequestAction::Replace(new_body) => {
               // Unknown body variants keep their host-owned payloads.
               if body_tag != REQUEST_BODY_BYTES && body_tag != REQUEST_BODY_EMPTY {
                  return;
               }
               if installed.host_alloc.is_none() {
                  if !NO_ALLOCATOR_LOGGED.swap(true, Ordering::Relaxed) {
                     log::warn!(
                        "discord desktop: no host allocator; replaced request bodies are skipped"
                     );
                  }
               } else {
                  let replacement = make_owned_bytes(new_body);
                  if body_tag == REQUEST_BODY_BYTES {
                     // SAFETY: the old body is a live `Bytes`.
                     unsafe { drop_bytes(body) };
                  }
                  // SAFETY: the Bytes slot is large enough and the tag is
                  // written last.
                  unsafe {
                     body
                        .add(8)
                        .cast::<RawBytes>()
                        .write_unaligned(replacement);
                     body.cast::<u64>().write_unaligned(REQUEST_BODY_BYTES);
                  }
               }
            },
         }

         if track {
            watched = net::watch_response(method_text, url_text);
         }
      }))
      .is_err()
   {
      log::error!("discord desktop: send_detour panicked");
   }

   // SAFETY: forward directly to the original `ReqwestTransport::send`.
   let future = unsafe { (installed.send)(self_ptr, req) };

   if track && !future.data.is_null() {
      net::track_response(future.data.addr(), watched);
   }

   future
}

unsafe extern "C" fn poll_detour(
   out: *mut c_void,
   future: *mut c_void,
   cx: *mut c_void,
) -> *mut c_void {
   let Some(installed) = INSTALLED.get() else {
      return out;
   };
   if out.is_null() {
      return out;
   }
   // SAFETY: forward to the original `SendFuture::poll` with the caller's
   // result buffer, which is as large as this build writes. A host panic must
   // not unwind across this `extern "C"` detour.
   let polled = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
      (installed.poll)(out, future, cx)
   }));
   if polled.is_err() {
      log::error!("quiet: HTTP poll panicked; returning the result buffer");
      return out;
   }

   let Some(layout) = installed.responses else {
      return out;
   };
   // SAFETY: the located layout puts the poll tag at word 0.
   let tag = unsafe { out.cast::<u64>().read_unaligned() };
   if tag == layout.pending {
      return out;
   }
   if tag == layout.err {
      // A failed future is finished; do not leave its record behind.
      net::take_response(future.addr());
      return out;
   }

   let Some(in_flight) = net::take_response(future.addr()) else {
      return out;
   };
   if panic::catch_unwind(AssertUnwindSafe(|| {
      // SAFETY: `out` is the live response; the body field is inside it.
      let body = unsafe { out.cast::<u8>().add(layout.body) };
      // SAFETY: the body enum's tag is a live u64.
      let body_tag = unsafe { body.cast::<u64>().read_unaligned() };
      if body_tag != RESPONSE_FULL {
         return;
      }
      // SAFETY: the full variant owns a live `Bytes` payload.
      let bytes = unsafe { body.add(8).cast::<RawBytes>().read_unaligned() };
      // SAFETY: the payload is live for this poll result.
      let body_bytes = unsafe { read_bytes(bytes.ptr, bytes.len) };
      // SAFETY: the located layout says the status is a live u16.
      let status = unsafe {
         out.cast::<u8>()
            .add(layout.status)
            .cast::<u16>()
            .read_unaligned()
      };
      let Some(new_body) = http::on_response(&in_flight.path, status, body_bytes) else {
         return;
      };
      let replacement = make_owned_bytes(new_body);
      // SAFETY: the full variant owns the old `Bytes`. The replacement is
      // already built, needs no tag change, and takes the same slot.
      unsafe {
         drop_bytes(body);
         body.add(8).cast::<RawBytes>().write_unaligned(replacement);
      }
   }))
   .is_err()
   {
      log::error!("discord desktop: poll_detour panicked");
   }

   out
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn owned_bytes_clone_and_drop_roundtrip() {
      let raw = make_owned_bytes(b"hello sleepy".to_vec());
      assert_eq!(raw.len, 12);
      // SAFETY: testing our own vtable clone and double drop.
      unsafe {
         let cloned = ((*raw.vtable).clone)(&raw.data, raw.ptr, raw.len);
         assert_eq!(read_bytes(cloned.ptr, cloned.len), b"hello sleepy");
         ((*raw.vtable).drop)(raw.data.load(Ordering::Relaxed), raw.ptr, raw.len);
         ((*cloned.vtable).drop)(cloned.data.load(Ordering::Relaxed), cloned.ptr, cloned.len);
      }
   }

   #[test]
   fn raw_vec_matches_the_compiler_string_layout() {
      let mut text = String::with_capacity(64);
      text.push_str("gg sans");
      // SAFETY: the mirror is read-only here, and the String is alive for
      // the reads.
      let raw = unsafe { &*(&raw const text).cast::<RawVec>() };
      assert_eq!(raw.cap, text.capacity());
      assert_eq!(raw.len, text.len());
      assert!(std::ptr::eq(raw.ptr.cast_const(), text.as_ptr()));
   }

   #[test]
   fn empty_to_vec_returns_a_valid_empty_vec() {
      let raw = make_owned_bytes(Vec::new());
      // SAFETY: consumes the value through its own vtable.
      let vec = unsafe { owned_bytes_to_vec(raw.data.load(Ordering::Relaxed), raw.ptr, raw.len) };
      assert_eq!(vec.len, 0);
      assert_eq!(vec.cap, 0);
      assert!(!vec.ptr.is_null());
   }
}

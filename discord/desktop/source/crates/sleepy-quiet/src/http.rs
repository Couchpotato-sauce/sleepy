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
/// The response body enum's `Stream(Box<dyn Stream>)` variant.
const RESPONSE_STREAM: u64 = 1;

/// A body stream item's tags: one chunk, the end, or not ready yet.
const STREAM_CHUNK: u64 = 0;
const STREAM_END: u64 = 2;
const STREAM_PENDING: u64 = u64::MAX;

// ---------------------------------------------------------------------------
// ABI mirror of Desktop Phoenix's `libdiscord/crates/http` transport types
// (verified against the shipped build). These are Rust layouts, so the same rustc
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
type HostDeallocFn = unsafe extern "C" fn(*mut u8, usize, usize);

struct Installed {
   send: SendFn,
   poll: PollFn,
   request: RequestLayout,
   /// `None` when the locator could not prove the poll result layout; the send
   /// hook then filters requests only.
   responses: Option<ResultLayout>,
   /// Replacement bodies need a host-allocated `Vec` for `Bytes::to_vec`.
   host_alloc: Option<HostAllocFn>,
   /// The host's own deallocator frees an inner body stream we replace.
   host_dealloc: Option<HostDeallocFn>,
}

static INSTALLED: OnceLock<Installed> = OnceLock::new();
static RESPONSES_READY: AtomicBool = AtomicBool::new(false);
static NO_ALLOCATOR_LOGGED: AtomicBool = AtomicBool::new(false);
static STREAM_FILTER: OnceLock<bool> = OnceLock::new();

/// Whether streamed response bodies are collected and filtered. The opt-out
/// exists because the stream vtable is the riskiest host ABI the loader
/// touches.
fn stream_filter_enabled() -> bool {
   *STREAM_FILTER.get_or_init(|| std::env::var_os("SLEEPY_NO_STREAM_FILTER").is_none())
}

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
   let pro = desktop::FRAME_PROLOGUE;
   // An unprovable poll layout is not read: the request fields are
   // different code, but the result buffer has no verified shape.
   let responses = found.responses.as_ref().ok().copied();
   let poll_fn = found.poll_fn;
   let request = found.request;
   let host_alloc = found.host_alloc.map(|addr| {
      // SAFETY: the locator verified the host allocator's signature.
      unsafe { std::mem::transmute::<usize, HostAllocFn>(addr) }
   });
   let host_dealloc = found.host_dealloc.map(|addr| {
      // SAFETY: the locator verified the host deallocator's signature.
      unsafe { std::mem::transmute::<usize, HostDeallocFn>(addr) }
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
               host_dealloc,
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
   if host_alloc.is_some() && host_dealloc.is_none() {
      log::warn!(
         "discord desktop: the host deallocator is missing; streamed response bodies stay unfiltered"
      );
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
   let addr = raw.ptr as usize;
   if raw.ptr.is_null()
      || addr < 0x10000
      || addr >> 47 != 0
      || raw.len > raw.cap
      || raw.len > 64 << 10
   {
      return None;
   }
   // SAFETY: host guarantees valid UTF-8 `String` bytes.
   str::from_utf8(unsafe { slice::from_raw_parts(raw.ptr, raw.len) }).ok()
}

/// # Safety
///
/// `ptr` is a live host buffer of `len` bytes for the returned lifetime.
unsafe fn read_bytes<'a>(ptr: *const u8, len: usize) -> Option<&'a [u8]> {
   if len == 0 {
      return Some(&[]);
   }
   let addr = ptr as usize;
   if ptr.is_null() || addr < 0x10000 || addr >> 47 != 0 || len > http::MAX_RESPONSE_BODY {
      return None;
   }
   // SAFETY: host guarantees the buffer is valid for `len` bytes.
   Some(unsafe { slice::from_raw_parts(ptr, len) })
}

/// # Safety
///
/// `raw` points at a live `http::Method` owned by the host.
unsafe fn read_method(raw: *const u8) -> &'static str {
   // No filter needs an extension method. Do not read its payload or treat
   // an unknown tag as GET.
   let addr = raw as usize;
   if raw.is_null() || addr < 0x10000 || addr >> 47 != 0 {
      return "";
   }
   // SAFETY: the caller guarantees a live `http::Method`.
   let tag = unsafe { raw.read() };
   STANDARD_METHODS
      .get(usize::from(tag))
      .copied()
      .unwrap_or_default()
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
   // The install publishes this before the entry jump, so a missing value is
   // an invariant failure; never unwind or abort across the FFI boundary.
   let Some(installed) = INSTALLED.get() else {
      log::error!("discord desktop: send_detour ran before INSTALLED was set");
      return RawPinnedFuture {
         data: std::ptr::null_mut(),
         vtable: std::ptr::null(),
      };
   };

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
         let Some(url_text) = (unsafe { read_str(url) }) else {
            return;
         };
         // SAFETY: `req` is a live request; the body field is inside it.
         let body = unsafe { base.add(layout.body) };
         // SAFETY: the body enum's tag is a live u64.
         let body_tag = unsafe { body.cast::<u64>().read_unaligned() };
         let body_bytes = if body_tag == REQUEST_BODY_BYTES {
            // SAFETY: the Bytes follows the tag and is live.
            let bytes = unsafe { body.add(8).cast::<RawBytes>().read_unaligned() };
            // SAFETY: the Bytes fields point at its live payload. An
            // unreadable body leaves the URL-only filters in charge.
            unsafe { read_bytes(bytes.ptr, bytes.len) }.unwrap_or_default()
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
                     body.add(8).cast::<RawBytes>().write_unaligned(replacement);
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
   let layout = installed.responses;
   // SAFETY: forward to the original `SendFuture::poll` with the caller's
   // result buffer, which is as large as this build writes.
   let polled = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
      (installed.poll)(out, future, cx)
   }));
   if polled.is_err() {
      log::error!("quiet: HTTP poll panicked; marking the result pending");
      if let Some(layout) = layout {
         // SAFETY: the located layout puts the poll tag at word 0, and the
         // caller's buffer is at least that large.
         unsafe { out.cast::<u64>().write_unaligned(layout.pending) };
      }
      return out;
   }

   let Some(layout) = layout else {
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
      // SAFETY: the located layout says the status is a live u16.
      let status = unsafe {
         out.cast::<u8>()
            .add(layout.status)
            .cast::<u16>()
            .read_unaligned()
      };
      if body_tag == RESPONSE_STREAM {
         // The transport streams every response body. Collect it and run the
         // filters when the stream ends; the replacement is one chunk.
         if installed.host_dealloc.is_none()
            || !stream_filter_enabled()
            || !(200..300).contains(&status)
         {
            return;
         }
         // SAFETY: the stream variant owns a live boxed stream.
         let inner = unsafe { body.add(8).cast::<RawPinnedFuture>().read_unaligned() };
         if inner.data.is_null() || inner.vtable.is_null() {
            return;
         }
         let replacement = stream_body::wrap(inner, in_flight, status);
         // SAFETY: the stream variant takes the replacement box in the same
         // two words, and the tag stays `RESPONSE_STREAM`.
         unsafe {
            body
               .add(8)
               .cast::<RawPinnedFuture>()
               .write_unaligned(replacement);
         }
         return;
      }
      if body_tag != RESPONSE_FULL {
         return;
      }
      // SAFETY: the full variant owns a live `Bytes` payload.
      let bytes = unsafe { body.add(8).cast::<RawBytes>().read_unaligned() };
      let original_len = bytes.len;
      // SAFETY: the payload is live for this poll result. An unreadable
      // body stays untouched instead of being filtered as empty.
      let Some(body_bytes) = (unsafe { read_bytes(bytes.ptr, bytes.len) }) else {
         return;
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
      crate::filters::gateway::trim_after_large_payload(original_len);
   }))
   .is_err()
   {
      log::error!("discord desktop: poll_detour panicked");
   }

   out
}

/// A `Box<dyn Stream>` replacement that collects a streamed response body,
/// runs the response filters when the stream ends, and yields the filtered
/// body as one chunk. The host polls and drops this wrapper through its own
/// `dyn Stream` vtable.
mod stream_body {
   use std::{
      ffi::c_void,
      mem,
      panic::{self, AssertUnwindSafe},
      ptr, slice,
      sync::atomic::{AtomicBool, AtomicPtr, Ordering},
   };

   use super::{INSTALLED, RawBytes, RawPinnedFuture, make_owned_bytes, net};
   use crate::filters::http;

   /// `Poll<Option<Result<Bytes, Error>>>`: the tag, then the payload.
   #[repr(C)]
   struct Item {
      tag: u64,
      bytes: RawBytes,
   }

   /// The body stream's `dyn Stream` vtable. Its methods use the Rust ABI, so
   /// declaring them here gives the same sret lowering as the host's trait.
   #[repr(C)]
   struct Vtable {
      drop: unsafe fn(*mut c_void),
      size: usize,
      align: usize,
      poll_next: unsafe fn(*mut c_void, *mut c_void) -> Item,
      size_hint: unsafe fn(*const c_void) -> (usize, Option<usize>),
   }

   struct Wrapped {
      inner: RawPinnedFuture,
      body: Vec<u8>,
      in_flight: Option<net::InFlight>,
      status: u16,
      done: bool,
      passthrough: bool,
      /// A chunk that has to be returned after the collected prefix.
      pending: Option<Item>,
      /// The host's own end item, re-emitted after a filtered chunk.
      end_item: Option<Item>,
   }

   // Size 0 keeps the host from freeing the box with its allocator; `drop`
   // frees it with ours.
   static VTABLE: Vtable = Vtable {
      drop: drop_stream,
      size: 0,
      align: 1,
      poll_next,
      size_hint,
   };

   /// Bodies above this size are forwarded chunk by chunk instead of being
   /// buffered in the loader; 16 MiB covers the largest API JSON responses.
   const COLLECT_MAX: usize = 16 << 20;

   static FILTERED_LOGGED: AtomicBool = AtomicBool::new(false);

   pub(super) fn wrap(
      inner: RawPinnedFuture,
      in_flight: net::InFlight,
      status: u16,
   ) -> RawPinnedFuture {
      let wrapped = Box::new(Wrapped {
         inner,
         body: Vec::new(),
         in_flight: Some(in_flight),
         status,
         done: false,
         passthrough: false,
         pending: None,
         end_item: None,
      });
      RawPinnedFuture {
         data: Box::into_raw(wrapped).cast(),
         vtable: (&raw const VTABLE).cast(),
      }
   }

   const fn inner_vtable(wrapped: &Wrapped) -> &'static Vtable {
      // SAFETY: `inner` is the host's own body stream, whose vtable has this
      // layout.
      unsafe { &*wrapped.inner.vtable.cast::<Vtable>() }
   }

   const fn end() -> Item {
      Item {
         tag: super::STREAM_END,
         bytes: RawBytes {
            vtable: ptr::null(),
            ptr: ptr::null(),
            len: 0,
            data: AtomicPtr::new(ptr::null_mut()),
         },
      }
   }

   /// Drops a chunk's host `Bytes` through its own vtable.
   fn drop_item(item: Item) {
      let bytes = item.bytes;
      if !bytes.vtable.is_null() {
         // SAFETY: the item is ours and dropped once.
         unsafe {
            ((*bytes.vtable).drop)(bytes.data.load(Ordering::Relaxed), bytes.ptr, bytes.len);
         }
      }
   }

   /// Copies a chunk's bytes and drops the host's `Bytes`.
   fn take_chunk(item: &Item, into: &mut Vec<u8>) {
      let bytes = &item.bytes;
      // A hostile or corrupt chunk length must not create a huge slice.
      if bytes.len > 0
         && bytes.len <= COLLECT_MAX
         && !bytes.ptr.is_null()
         && (bytes.ptr as usize) >= 0x10000
      {
         // SAFETY: a chunk's `Bytes` holds `len` bytes at `ptr`.
         let chunk = unsafe { slice::from_raw_parts(bytes.ptr, bytes.len) };
         // Reserve exactly the incoming chunk so geometric growth cannot
         // allocate far past `COLLECT_MAX`.
         into.reserve_exact(chunk.len());
         into.extend_from_slice(chunk);
      }
      if !bytes.vtable.is_null() {
         // SAFETY: the chunk is ours to drop, once, through its own vtable.
         unsafe {
            ((*bytes.vtable).drop)(bytes.data.load(Ordering::Relaxed), bytes.ptr, bytes.len);
         }
      }
   }

   unsafe fn poll_next(this: *mut c_void, cx: *mut c_void) -> Item {
      // SAFETY: the host polls the box `wrap` made.
      let wrapped = unsafe { &mut *this.cast::<Wrapped>() };
      if let Some(item) = wrapped.pending.take() {
         return item;
      }
      if wrapped.done {
         return wrapped.end_item.take().unwrap_or_else(end);
      }
      if wrapped.passthrough {
         // SAFETY: the inner stream is polled with the host's own context.
         return unsafe { (inner_vtable(wrapped).poll_next)(wrapped.inner.data, cx) };
      }
      loop {
         // SAFETY: the inner stream is polled with the host's own context.
         let item = unsafe { (inner_vtable(wrapped).poll_next)(wrapped.inner.data, cx) };
         match item.tag {
            super::STREAM_CHUNK => {
               let Some(grown) = wrapped.body.len().checked_add(item.bytes.len) else {
                  wrapped.passthrough = true;
                  wrapped.in_flight = None;
                  return item;
               };
               if grown > COLLECT_MAX {
                  // Hand the collected prefix back first, then forward the
                  // rest untouched so no chunk is lost.
                  wrapped.passthrough = true;
                  let prefix = mem::take(&mut wrapped.body);
                  if prefix.is_empty() {
                     wrapped.in_flight = None;
                     return item;
                  }
                  wrapped.pending = Some(item);
                  return Item {
                     tag: super::STREAM_CHUNK,
                     bytes: make_owned_bytes(prefix),
                  };
               }
               take_chunk(&item, &mut wrapped.body);
            },
            super::STREAM_END => {
               wrapped.done = true;
               let end_item = item;
               let original = mem::take(&mut wrapped.body);
               let original_len = original.len();
               let filtered = wrapped.in_flight.take().and_then(|in_flight| {
                  panic::catch_unwind(AssertUnwindSafe(|| {
                     http::on_response(&in_flight.path, wrapped.status, &original)
                  }))
                  .ok()
                  .flatten()
               });
               let body = filtered.unwrap_or(original);
               if original_len >= 4 << 20 {
                  crate::filters::gateway::trim_after_large_payload(original_len);
               }
               if body.is_empty() {
                  return end_item;
               }
               if !FILTERED_LOGGED.swap(true, Ordering::Relaxed) {
                  log::info!("discord desktop: filtered a streamed response body");
               }
               wrapped.end_item = Some(end_item);
               return Item {
                  tag: super::STREAM_CHUNK,
                  bytes: make_owned_bytes(body),
               };
            },
            super::STREAM_PENDING => return item,
            _ => {
               // An unknown tag could be a pending item under a different
               // layout. Forward it and stop collecting instead of ending
               // the stream early; the host handles the rest untouched.
               wrapped.passthrough = true;
               wrapped.body.clear();
               wrapped.in_flight = None;
               return item;
            },
         }
      }
   }

   const unsafe fn size_hint(_this: *const c_void) -> (usize, Option<usize>) {
      (0, None)
   }

   unsafe fn drop_stream(this: *mut c_void) {
      // SAFETY: `this` is the box `wrap` leaked, dropped once.
      let mut wrapped = unsafe { Box::from_raw(this.cast::<Wrapped>()) };
      // A canceled stream can still own the chunk held in `pending`, and a
      // completed one can own the end item. Both carry host allocations that
      // their vtables must release.
      if let Some(item) = wrapped.pending.take() {
         drop_item(item);
      }
      if let Some(item) = wrapped.end_item.take() {
         drop_item(item);
      }
      let vtable = inner_vtable(&wrapped);
      if !wrapped.inner.data.is_null() {
         // SAFETY: drops the host's stream in place, once.
         unsafe { (vtable.drop)(wrapped.inner.data) };
         if vtable.size > 0
            && let Some(dealloc) = INSTALLED.get().and_then(|inst| inst.host_dealloc)
         {
            // SAFETY: the host boxed the stream with its own allocator at
            // this size and alignment.
            unsafe { dealloc(wrapped.inner.data.cast(), vtable.size, vtable.align) };
         }
      }
      // `wrapped` drops the collected body and the in-flight record here.
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   mod streamed_body {
      use std::{
         ffi::c_void,
         ptr,
         sync::atomic::{AtomicPtr, AtomicUsize, Ordering},
      };

      use super::super::{
         RawBytes, RawPinnedFuture, make_owned_bytes, net, read_bytes, stream_body,
      };

      #[repr(C)]
      struct TestItem {
         tag: u64,
         bytes: RawBytes,
      }

      #[repr(C)]
      struct TestVtable {
         drop: unsafe fn(*mut c_void),
         size: usize,
         align: usize,
         poll_next: unsafe fn(*mut c_void, *mut c_void) -> TestItem,
         size_hint: unsafe fn(*const c_void) -> (usize, Option<usize>),
      }

      struct FakeStream {
         chunks: Vec<Vec<u8>>,
         at: usize,
      }

      static DROPS: AtomicUsize = AtomicUsize::new(0);

      unsafe fn fake_poll_next(this: *mut c_void, _cx: *mut c_void) -> TestItem {
         // SAFETY: the test owns the box this pointer came from.
         let fake = unsafe { &mut *this.cast::<FakeStream>() };
         if let Some(chunk) = fake.chunks.get(fake.at) {
            fake.at += 1;
            return TestItem {
               tag: 0,
               bytes: make_owned_bytes(chunk.clone()),
            };
         }
         TestItem {
            tag: 2,
            bytes: RawBytes {
               vtable: ptr::null(),
               ptr: ptr::null(),
               len: 0,
               data: AtomicPtr::new(ptr::null_mut()),
            },
         }
      }

      unsafe fn fake_drop(this: *mut c_void) {
         DROPS.fetch_add(1, Ordering::Relaxed);
         // SAFETY: the test boxed this `FakeStream` and drops it once.
         drop(unsafe { Box::from_raw(this.cast::<FakeStream>()) });
      }

      const unsafe fn fake_size_hint(_this: *const c_void) -> (usize, Option<usize>) {
         (0, None)
      }

      static FAKE_VTABLE: TestVtable = TestVtable {
         drop: fake_drop,
         size: 0,
         align: 1,
         poll_next: fake_poll_next,
         size_hint: fake_size_hint,
      };

      fn fake(chunks: &[&[u8]]) -> RawPinnedFuture {
         let stream = Box::new(FakeStream {
            chunks: chunks.iter().map(|chunk| chunk.to_vec()).collect(),
            at: 0,
         });
         RawPinnedFuture {
            data: Box::into_raw(stream).cast(),
            vtable: (&raw const FAKE_VTABLE).cast(),
         }
      }

      fn wrapped(chunks: &[&[u8]], path: &str, status: u16) -> RawPinnedFuture {
         stream_body::wrap(
            fake(chunks),
            net::InFlight {
               path: path.to_owned(),
            },
            status,
         )
      }

      unsafe fn poll_once(future: RawPinnedFuture) -> TestItem {
         // SAFETY: the wrapper's vtable has the same `dyn Stream` shape.
         let vtable = unsafe { &*future.vtable.cast::<TestVtable>() };
         // SAFETY: the test polls a live wrapper with a null context; the
         // wrapper and its fake inner ignore the context.
         unsafe { (vtable.poll_next)(future.data, ptr::null_mut()) }
      }

      unsafe fn drop_wrapper(future: RawPinnedFuture) {
         // SAFETY: drops the wrapper once through its own vtable.
         let vtable = unsafe { &*future.vtable.cast::<TestVtable>() };
         // SAFETY: the wrapper is live and dropped once.
         unsafe { (vtable.drop)(future.data) };
      }

      #[test]
      fn a_streamed_user_body_is_filtered_when_it_ends() {
         let json = br#"{"id":"1","primary_guild":{"tag":"TEST"}}"#;
         let future = wrapped(&[json, b""], "/users/@me", 200);
         // SAFETY: the wrapper is live.
         let chunk = unsafe { poll_once(future) };
         assert_eq!(chunk.tag, 0);
         // SAFETY: the replacement chunk points at its own bytes.
         let body = unsafe { read_bytes(chunk.bytes.ptr, chunk.bytes.len) }.unwrap();
         let text = String::from_utf8_lossy(body);
         assert!(text.contains("\"primary_guild\":null"), "{text}");
         // SAFETY: the item is unreachable after this call.
         unsafe {
            ((*chunk.bytes.vtable).drop)(
               chunk.bytes.data.load(Ordering::Relaxed),
               chunk.bytes.ptr,
               chunk.bytes.len,
            );
         }
         // SAFETY: the wrapper is still live.
         let end = unsafe { poll_once(future) };
         assert_eq!(end.tag, 2);
         // SAFETY: the wrapper is dropped once.
         unsafe { drop_wrapper(future) };
         assert!(DROPS.load(Ordering::Relaxed) >= 1);
      }

      #[test]
      fn a_streamed_error_status_keeps_its_bytes() {
         let future = wrapped(&[b"server error"], "/users/@me", 500);
         // SAFETY: the wrapper is live.
         let chunk = unsafe { poll_once(future) };
         assert_eq!(chunk.tag, 0);
         // SAFETY: the chunk points at its own bytes.
         let body = unsafe { read_bytes(chunk.bytes.ptr, chunk.bytes.len) }.unwrap();
         assert_eq!(body, b"server error");
         // SAFETY: the item is unreachable after this call.
         unsafe {
            ((*chunk.bytes.vtable).drop)(
               chunk.bytes.data.load(Ordering::Relaxed),
               chunk.bytes.ptr,
               chunk.bytes.len,
            );
         }
         // SAFETY: the wrapper is live until the next poll.
         let end = unsafe { poll_once(future) };
         assert_eq!(end.tag, 2);
         // SAFETY: the wrapper is dropped once.
         unsafe { drop_wrapper(future) };
      }
   }

   #[test]
   fn unreadable_bytes_are_refused() {
      // SAFETY: testing the guard paths only; none of these pointers is
      // dereferenced.
      unsafe {
         assert_eq!(read_bytes(std::ptr::null(), 1), None);
         assert_eq!(read_bytes(0x1000 as *const u8, 1), None);
         assert_eq!(
            read_bytes(0x1_0000 as *const u8, http::MAX_RESPONSE_BODY + 1),
            None
         );
         assert_eq!(read_bytes(0x1_0000 as *const u8, 0), Some(&[][..]));
      }
   }

   #[test]
   fn owned_bytes_clone_and_drop_roundtrip() {
      let raw = make_owned_bytes(b"hello sleepy".to_vec());
      assert_eq!(raw.len, 12);
      // SAFETY: testing our own vtable clone and double drop.
      unsafe {
         let cloned = ((*raw.vtable).clone)(&raw.data, raw.ptr, raw.len);
         assert_eq!(
            read_bytes(cloned.ptr, cloned.len),
            Some(&b"hello sleepy"[..])
         );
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

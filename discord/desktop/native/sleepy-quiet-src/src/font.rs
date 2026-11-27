//! Draws Discord's text with the desktop's default font.
//!
//! GPUI resolves a `SharedString` family name through the system font
//! database. The loader rewrites the family field on every `Div` and
//! `TextBlock` style it already hooks, so the whole client follows the
//! desktop font without a second font stack or a bundled typeface.

use std::{
   process::Command,
   sync::{
      OnceLock,
      atomic::{AtomicUsize, Ordering},
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::desktop;

/// `StyleRefinement.text.font_family`, and the byte width of the refinement.
static FONT_OFFSET: AtomicUsize = AtomicUsize::new(0);
static STYLE_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Detected once at startup; `SLEEPY_SYSTEM_FONT` overrides it.
static FAMILY: OnceLock<&'static str> = OnceLock::new();

pub fn install(image: &Image<'static>) {
   let gpui = match desktop::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("system font: {err}");
         return;
      }
   };
   let style = match desktop::gpui_style(image, &gpui) {
      Ok(style) => style,
      Err(err) => {
         log::warn!("system font: {err}");
         return;
      }
   };
   FONT_OFFSET.store(style.font_family, Ordering::Release);
   STYLE_BYTES.store(style.bytes, Ordering::Release);
   let family = std::env::var("SLEEPY_SYSTEM_FONT")
      .ok()
      .map(|value| value.trim().to_owned())
      .filter(|value| !value.is_empty())
      .unwrap_or_else(detect);
   let family: &'static str = Box::leak(family.into_boxed_str());
   let _ = FAMILY.set(family);
   log::info!("system font: {family}");
}

/// The first family fontconfig answers for `sans-serif`, or a generic name
/// when fontconfig is unavailable.
fn detect() -> String {
   let output = Command::new("fc-match")
      .args(["-f", "%{family[0]}", "sans-serif"])
      .output();
   output
      .ok()
      .filter(|output| output.status.success())
      .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
      .filter(|family| !family.is_empty())
      .unwrap_or_else(|| "sans-serif".to_owned())
}

/// Writes the system family into a live `StyleRefinement` when `enabled`.
///
/// # Safety
///
/// `style` must be the pointer `Div::style_mut` returned for a live style
/// refinement, and the decoded offsets must belong to the running build. The
/// caller is inside the GPUI hook, so this holds.
pub unsafe fn apply(style: *mut u8, enabled: bool) {
   if style.is_null() || !enabled {
      return;
   }
   let offset = FONT_OFFSET.load(Ordering::Acquire);
   let bytes = STYLE_BYTES.load(Ordering::Acquire);
   if offset == 0 || offset + 24 > bytes {
      return;
   }
   let Some(family) = FAMILY.get() else {
      return;
   };
   // `SharedString` is `{ tag: u8, pad: [u8; 7], ptr: *const u8, len: usize }`;
   // tag 0x18 is a static string and never allocates or drops. Tag 0x19 is an
   // owned `Arc<str>` allocated by Discord; replacing it without the host's
   // drop ABI would leak it, so leave that style alone.
   #[repr(C)]
   #[derive(Clone, Copy)]
   struct RawSharedString {
      tag: u8,
      pad: [u8; 7],
      ptr: *const u8,
      len: usize,
   }
   // SAFETY: the caller guarantees the style pointer and the field fit.
   let old = unsafe {
      style
         .add(offset)
         .cast::<RawSharedString>()
         .read_unaligned()
   };
   if old.tag == 0x19 {
      return;
   }
   if old.tag == 0x18 && old.ptr == family.as_ptr() && old.len == family.len() {
      return;
   }
   let raw = RawSharedString {
      tag: 0x18,
      pad: [0; 7],
      ptr: family.as_ptr(),
      len: family.len(),
   };
   // SAFETY: the caller guarantees the style pointer and the field fit.
   unsafe {
      style
         .add(offset)
         .cast::<RawSharedString>()
         .write_unaligned(raw);
   }
}

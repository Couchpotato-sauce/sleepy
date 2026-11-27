//! Hides the "Not Staff" header tag.
//!
//! The tag is a `TextBlock` rather than a `Div` with an id, so the id hooks
//! never see it. The constructor receives the title and subtitle as
//! `SharedString`s; when either says "Not Staff", the returned Div is set to
//! `display: none`.

use std::sync::{
   OnceLock,
   atomic::{
      AtomicUsize,
      Ordering,
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::desktop;

use crate::{config, font};

type TextBlockFn = unsafe extern "C" fn(*mut u8, *const u8, *const u8) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL: OnceLock<TextBlockFn> = OnceLock::new();
static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);

pub fn install(image: &Image<'static>) {
   let gpui = match desktop::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("staff tag: {err}");
         return;
      },
   };
   let style = match desktop::gpui_style(image, &gpui) {
      Ok(style) => style,
      Err(err) => {
         log::warn!("staff tag: {err}");
         return;
      },
   };
   STYLE_MUT.store(gpui.div_style_mut, Ordering::Release);
   DISPLAY.store(style.display, Ordering::Release);
   const HOOK_LEN: usize = 22;
   let prologue = phoenix_hook::pattern::Pattern::new(
      "55 41 57 41 56 53 48 81 EC 38 07 00 00 49 89 D6 48 89 F3 49 89 FF",
   );
   crate::mark_patched_range(gpui.text_block, HOOK_LEN);
   // SAFETY: constructor time, before Discord's threads.
   let trampoline = match unsafe {
      image.hook_entry(
         gpui.text_block,
         prologue,
         HOOK_LEN,
         detour as *const () as usize,
      )
   } {
      Ok(trampoline) => trampoline,
      Err(err) => {
         let head = image.read(gpui.text_block, 24).unwrap_or_default();
         log::warn!("staff tag: {err} @ {:#x} bytes {head:02x?}", gpui.text_block);
         return;
      },
   };
   // SAFETY: the trampoline replays the displaced prologue.
   let original = unsafe { std::mem::transmute::<usize, TextBlockFn>(trampoline) };
   let _ = ORIGINAL.set(original);
   log::info!("staff tag: text block hooked @ {:#x}", gpui.text_block);
}

unsafe fn string(ptr: *const u8) -> Option<&'static [u8]> {
   if ptr.is_null() {
      return None;
   }
   // SAFETY: the caller passes a live `SharedString`: tag, ptr, len.
   unsafe {
      let tag = *ptr;
      let data = *ptr.add(8).cast::<*const u8>();
      let len = *ptr.add(16).cast::<usize>();
      if data.is_null() || len == 0 || len >= 128 {
         return None;
      }
      let data = if tag == 0x19 { data.add(16) } else { data };
      Some(std::slice::from_raw_parts(data, len))
   }
}

unsafe extern "C" fn detour(out: *mut u8, title: *const u8, subtitle: *const u8) -> *mut u8 {
   let flags = config::flags();
   let is_tag = flags.staff_tag
      && [unsafe { string(title) }, unsafe { string(subtitle) }]
         .into_iter()
         .flatten()
         .any(|text| {
            let text = text.trim_ascii();
            let text = text.strip_prefix(b"@").unwrap_or(text).trim_ascii();
            text.eq_ignore_ascii_case(b"not staff")
         });
   let original = *ORIGINAL.wait();
   // SAFETY: forwards TextBlock::new's own arguments.
   let ret = unsafe { original(out, title, subtitle) };
   if (is_tag || flags.system_font) && !ret.is_null() {
      let style_mut = STYLE_MUT.load(Ordering::Acquire);
      if style_mut != 0 {
         // SAFETY: the Div was just built in `ret`.
         let style = unsafe { std::mem::transmute::<usize, StyleMutFn>(style_mut)(ret) };
         if !style.is_null() {
            if is_tag {
               // SAFETY: `display` was read from this build's StyleRefinement.
               unsafe { *style.add(DISPLAY.load(Ordering::Acquire)) = 3 };
            }
            if flags.system_font {
               // SAFETY: `style` is the live StyleRefinement this call returned.
               unsafe { font::apply(style, true) };
            }
         }
      }
   }
   ret
}

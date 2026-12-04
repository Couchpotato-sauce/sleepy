//! Hides the "Not Staff" header tag.
//!
//! The tag is a `TextBlock` rather than a `Div` with an id, so the id hooks
//! never see it. The constructor receives the title and subtitle as
//! `SharedString`s; when either says "Not Staff", the returned Div is set to
//! `display: none`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
   OnceLock,
   atomic::{
      AtomicUsize,
      Ordering,
   },
};

use phoenix_hook::image::Image;

use crate::{config, font};

type TextBlockFn = unsafe extern "C" fn(*mut u8, *const u8, *const u8) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL: OnceLock<TextBlockFn> = OnceLock::new();
static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);
pub fn install(image: &Image<'static>) {
   let gpui = match crate::locs::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("staff tag: {err}");
         return;
      },
   };
   let style = match crate::locs::gpui_style(image, &gpui) {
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
   // SAFETY: constructor time, before Discord's threads. Publish before the
   // entry patch so the detour never observes an empty slot.
   let hooked = unsafe {
      image.hook_entry_with(
         gpui.text_block,
         prologue,
         HOOK_LEN,
         detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, TextBlockFn>(trampoline);
            let _ = ORIGINAL.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("staff tag: text block hooked @ {:#x}", gpui.text_block),
      Err(err) => {
         let head = image.read(gpui.text_block, 24).unwrap_or_default();
         log::warn!(
            "staff tag: {err} @ {:#x} bytes {head:02x?}",
            gpui.text_block
         );
      },
   }
}

unsafe extern "C" fn detour(out: *mut u8, title: *const u8, subtitle: *const u8) -> *mut u8 {
   let prep = catch_unwind(AssertUnwindSafe(|| {
      let flags = config::flags();
      // SAFETY: TextBlock::new passes live SharedStrings for this call.
      let title_text = unsafe { crate::shared_string::bytes(title) };
      // SAFETY: TextBlock::new passes live SharedStrings for this call.
      let subtitle_text = unsafe { crate::shared_string::bytes(subtitle) };
      let is_tag = flags.staff_tag
         && [title_text, subtitle_text]
            .into_iter()
            .flatten()
            .any(|text| {
               let text = text.trim_ascii();
               let text = text.strip_prefix(b"@").unwrap_or(text).trim_ascii();
               text.eq_ignore_ascii_case(b"not staff")
            });
      let is_boost_label = flags.server_boost
         && [title_text, subtitle_text]
            .into_iter()
            .flatten()
            .any(|text| {
               let text = text.trim_ascii();
               text.eq_ignore_ascii_case(b"server boosts")
                  || text.eq_ignore_ascii_case(b"boost goal")
                  || text.eq_ignore_ascii_case(b"boost this server")
            });
      (flags, is_tag, is_boost_label)
   }));
   let original = *ORIGINAL.wait();
   // SAFETY: forwards TextBlock::new's own arguments.
   let ret = unsafe { original(out, title, subtitle) };
   if let Ok((flags, is_tag, is_boost_label)) = prep {
      let changed = (is_tag || is_boost_label || flags.system_font) && !ret.is_null();
      if changed {
         let _ = catch_unwind(AssertUnwindSafe(|| {
            let style_mut = STYLE_MUT.load(Ordering::Acquire);
            if style_mut != 0 {
               // SAFETY: the Div was just built in `ret`.
               let style = unsafe { std::mem::transmute::<usize, StyleMutFn>(style_mut)(ret) };
               if !style.is_null() {
                  if is_tag || is_boost_label {
                     // SAFETY: `display` was read from this build's StyleRefinement.
                     unsafe { *style.add(DISPLAY.load(Ordering::Acquire)) = 3 };
                  }
                  if flags.system_font {
                     // SAFETY: `style` is the live StyleRefinement this call returned.
                     unsafe { font::apply(style) };
                  }
               }
            }
         }));
      }
   }
   ret
}

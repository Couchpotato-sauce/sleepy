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
      AtomicBool,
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
/// The emoji host-font exemption is a 2334 workaround. Build 2383 is tested
/// without it; set to false there until the client proves it still needs it.
static EMOJI_EXEMPT: AtomicBool = AtomicBool::new(true);

pub fn install(image: &Image<'static>) {
   EMOJI_EXEMPT.store(
      phoenix_sigs::desktop::is_2334(image),
      Ordering::Release,
   );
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
      // On 2334 a desktop UI family has no color glyphs, and GPUI does not
      // fall back reliably for an explicitly set family. Emoji labels keep the
      // host font so reaction slots and suggestions stay visible; newer builds
      // apply the system font so the client's glyph handling can be checked.
      let is_emoji = flags.system_font
         && EMOJI_EXEMPT.load(Ordering::Acquire)
         && [title_text, subtitle_text]
            .into_iter()
            .flatten()
            .any(contains_emoji);
      if is_emoji && crate::divhide::ui_logging() {
         use std::sync::atomic::{AtomicUsize, Ordering};
         static LOGGED: AtomicUsize = AtomicUsize::new(0);
         if LOGGED.fetch_add(1, Ordering::Relaxed) < 64 {
            log::info!("ui text: emoji label keeps the host font");
         }
      }
      (flags, is_tag, is_boost_label, is_emoji)
   }));
   let original = *ORIGINAL.wait();
   // SAFETY: forwards TextBlock::new's own arguments.
   let ret = unsafe { original(out, title, subtitle) };
   if let Ok((flags, is_tag, is_boost_label, is_emoji)) = prep {
      let changed = (is_tag || is_boost_label || (flags.system_font && !is_emoji))
         && !ret.is_null();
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
                  if flags.system_font && !is_emoji {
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

/// Whether the text contains a codepoint from the emoji blocks. Only the
/// ranges that carry color emoji are checked; the scan tolerates invalid or
/// truncated UTF-8 and never allocates.
fn contains_emoji(text: &[u8]) -> bool {
   let mut at = 0;
   while at < text.len() {
      let lead = text[at];
      let (codepoint, len) = match lead {
         0x00..=0x7F => (u32::from(lead), 1),
         0xC2..=0xDF if at + 1 < text.len() => {
            ((u32::from(lead & 0x1F) << 6) | u32::from(text[at + 1] & 0x3F), 2)
         },
         0xE0..=0xEF if at + 2 < text.len() => (
            (u32::from(lead & 0x0F) << 12)
               | (u32::from(text[at + 1] & 0x3F) << 6)
               | u32::from(text[at + 2] & 0x3F),
            3,
         ),
         0xF0..=0xF4 if at + 3 < text.len() => (
            (u32::from(lead & 0x07) << 18)
               | (u32::from(text[at + 1] & 0x3F) << 12)
               | (u32::from(text[at + 2] & 0x3F) << 6)
               | u32::from(text[at + 3] & 0x3F),
            4,
         ),
         _ => (0, 1),
      };
      if matches!(codepoint, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF) {
         return true;
      }
      at += len;
   }
   false
}

#[cfg(test)]
mod tests {
   use super::contains_emoji;

   #[test]
   fn finds_color_emoji_and_ignores_plain_text() {
      assert!(contains_emoji("👍".as_bytes()));
      assert!(contains_emoji("glow \u{1F600}!".as_bytes()));
      assert!(contains_emoji("❤".as_bytes()));
      assert!(contains_emoji("⭐".as_bytes()));
      assert!(!contains_emoji(b"hello"));
      assert!(!contains_emoji("é".as_bytes()));
      assert!(!contains_emoji(b""));
      assert!(!contains_emoji(b"\xF0\x9F"));
      assert!(!contains_emoji(b"\xF5\x80\x80\x80"));
   }
}

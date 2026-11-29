//! Keeps mana-html scrollbars visible.
//!
//! The hosted menu stylesheet hides the scrollbar thumb and track
//! (`visibility:hidden`) and only shows them under `:hover`, with a
//! `scrollbar-color:transparent transparent` fallback for engines without the
//! WebKit pseudo-elements. On a popover that appears under the pointer the
//! hover state can arrive late or flicker, so the scrollbar hides and shows
//! while the menu is open and the menu looks jittery.
//!
//! The patch replaces the hidden value with an invalid keyword, so the
//! declaration is ignored and the default scrollbar visibility remains. It
//! makes the fallback color `auto`. Every replacement keeps the original
//! length, so no CSS offset moves.

use phoenix_hook::image::Image;

/// The hidden default rule in the WebKit scrollbar path.
const WEBKIT: &[u8] = b"::-webkit-scrollbar-track{visibility:hidden}";
const HIDDEN: &[u8] = b"hidden";
/// Not a CSS visibility value; the declaration is dropped.
const INVALID: &[u8] = b"visibl";
const FALLBACK: &[u8] = b"scrollbar-color:transparent transparent";
const AUTO: &[u8] = b"scrollbar-color:auto";

/// Replaces `pattern` at every occurrence with `replacement` of the same
/// length. Returns how many occurrences were rewritten.
fn rewrite(
   image: &Image<'static>,
   name: &'static str,
   pattern: &[u8],
   replacement: &[u8],
) -> usize {
   if pattern.len() != replacement.len() {
      return 0;
   }
   let mut changed = 0;
   for at in crate::locs::find_bytes(image, name, pattern) {
      if image.read(at, replacement.len()) == Some(replacement) {
         continue;
      }
      // SAFETY: the page belongs to this binary's stylesheet mapping, the
      // replacement has the same length, and this runs from the constructor
      // before the host's threads read the CSS.
      if unsafe { image.write_code(at, replacement) }.is_ok() {
         changed += 1;
      }
   }
   changed
}

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_SCROLLBAR_PATCH").is_some() {
      return;
   }
   let Some(hidden_at) = WEBKIT
      .windows(HIDDEN.len())
      .position(|window| window == HIDDEN)
   else {
      return;
   };
   let mut invalid = WEBKIT.to_vec();
   invalid[hidden_at..hidden_at + HIDDEN.len()].copy_from_slice(INVALID);
   let webkit = rewrite(image, "scan:ui-webkit", WEBKIT, &invalid);

   let mut fallback = AUTO.to_vec();
   fallback.resize(FALLBACK.len(), b' ');
   let colors = rewrite(image, "scan:ui-fallback", FALLBACK, &fallback);

   if webkit > 0 || colors > 0 {
      log::info!("ui: scrollbar visibility defaults patched ({webkit} webkit, {colors} color)");
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn replacements_keep_the_css_lengths() {
      let hidden_at = WEBKIT
         .windows(HIDDEN.len())
         .position(|window| window == HIDDEN)
         .unwrap();
      let mut invalid = WEBKIT.to_vec();
      invalid[hidden_at..hidden_at + HIDDEN.len()].copy_from_slice(INVALID);
      assert_eq!(invalid.len(), WEBKIT.len());
      assert_eq!(&invalid[hidden_at..hidden_at + HIDDEN.len()], INVALID);
      assert_eq!(FALLBACK.len(), 39);
      assert_eq!(AUTO.len(), 20);
   }
}

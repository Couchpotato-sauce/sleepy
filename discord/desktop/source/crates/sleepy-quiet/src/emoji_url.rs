//! Static-image fallback for custom emoji.
//!
//! The expressions renderer builds a custom emoji URL with a `gif` extension
//! when the emoji is animated and a `png` extension otherwise. In the quick
//! reaction strip and the Add Reaction submenu the animated GIF source can
//! stay blank while the same emoji renders in the picker. The URL builder
//! has no separate static fallback, so this patch keeps its animated flag
//! clear: the URL always names the static PNG, which exists for every custom
//! emoji. The picker and other surfaces keep their own image sources.

use phoenix_hook::image::{BuildId, Image};

const BUILD_2334: [u8; 20] = [
   0xcb, 0xe4, 0xba, 0x16, 0xfb, 0xcb, 0x47, 0xd4, 0x65, 0x3b, 0x5a, 0x66, 0x6f, 0x7d, 0xd6, 0xf6,
   0x5b, 0xcb, 0xb8, 0x25,
];

/// `getEmojiURL` on the 2334 image.
const FUNCTION: usize = 0x18c4_ec77;
/// The entry shape that proves the URL builder.
const HEAD: &[u8] = &[
   0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x58, 0x49, 0x89, 0xf6,
];
/// `test ecx, ecx; cmovne rdx, rax`: ecx selects `gif` over `png`.
const SITE: usize = 0x18c4_ec9c;
const CHECK: &[u8] = &[0x85, 0xc9, 0x48, 0x0f, 0x45, 0xd0];
/// `xor ecx, ecx`: the `png` branch stays selected.
const PATCH: &[u8] = &[0x31, 0xc9];

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_EMOJI_STATIC").is_some() {
      return;
   }
   if image.build_id.as_ref().map(BuildId::as_bytes) != Some(&BUILD_2334)
      || image.eh_frame_hdr.is_none() || image.pointer_width != 8
   {
      log::warn!("emoji images: no verified url builder for this build");
      return;
   }
   let Some(base) = image.segments.iter().map(|segment| segment.addr).min() else {
      log::warn!("emoji images: no image base");
      return;
   };
   let Some(at) = base.checked_add(SITE) else {
      log::warn!("emoji images: site overflow");
      return;
   };
   let Some(function) = base.checked_add(FUNCTION) else {
      log::warn!("emoji images: function overflow");
      return;
   };
   let Some((start, end)) = image.function_bounds(at) else {
      log::warn!("emoji images: no function bounds");
      return;
   };
   if start != function
      || at.checked_add(PATCH.len()).is_none_or(|stop| stop > end)
      || !image.is_code(at)
      || image.read(function, HEAD.len()) != Some(HEAD)
      || image.read(at, CHECK.len()) != Some(CHECK)
   {
      log::warn!("emoji images: url builder changed; leaving it");
      return;
   }
   // SAFETY: the function, entry and selector were checked in this exact
   // image. The two-byte write keeps the instruction boundary and runs before
   // the host threads can build a URL.
   match unsafe { image.write_code(at, PATCH) } {
      Ok(()) => log::info!("emoji images: static png fallback @ {at:#x}"),
      Err(err) => log::warn!("emoji images: {err}"),
   }
}

#[cfg(test)]
mod tests {
   use super::{CHECK, HEAD, PATCH};

   #[test]
   fn the_selector_patch_keeps_the_png_branch() {
      assert_eq!(CHECK.len(), 6);
      assert_eq!(PATCH.len(), 2);
      // test ecx, ecx -> xor ecx, ecx; the following cmovne is not taken.
      assert_eq!(&CHECK[..2], &[0x85, 0xc9]);
      assert_eq!(PATCH, &[0x31, 0xc9]);
      assert_eq!(CHECK[2..], [0x48, 0x0f, 0x45, 0xd0]);
      assert_eq!(HEAD[0], 0x41);
   }
}

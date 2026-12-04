//! Verified no-badge paths for exact Linux Phoenix builds.
//!
//! A generic optional-field test could skip a different sibling element or
//! bypass drops in another build. Select a recipe by build ID before checking
//! its individual sites.

use phoenix_hook::image::Image;

use crate::Found;

mod linux_2498;

/// The verified in-place write that makes a tag row take its no-badge path.
#[derive(Clone, Copy, Debug)]
pub struct TagBadgeSkip {
   pub surface: &'static str,
   pub at: usize,
   pub patch: &'static [u8],
}

/// Finds all the verified writes for this build or returns no recipe.
/// Each build has its own set of supported surfaces.
pub fn server_tag_badges(image: &Image<'_>) -> Found<Vec<TagBadgeSkip>> {
   const UNSUPPORTED: &str = "no verified badge branches for this build";
   if image.eh_frame_hdr.is_none() || image.pointer_width != 8 {
      return Err(UNSUPPORTED.to_owned());
   }
   let base = || image.segments.iter().map(|segment| segment.addr).min().ok_or("no image base");
   if super::is_2498(image) && phoenix_hook::x86::Abi::of(image) == phoenix_hook::x86::Abi::SysV {
      return linux_2498::locate(image, base()?).map(Vec::from);
   }
   Err(UNSUPPORTED.to_owned())
}

// Keep the original displacement and the end of the instruction. A near
// jump needs the leading NOP: JMP rel32 is one byte shorter than JE rel32.
fn force_je(at: usize, code: &[u8]) -> Option<(usize, &'static [u8])> {
   let (len, displacement, patch): (_, _, &[_]) = match code {
      [0x74, rel, ..] => (2, isize::from(rel.cast_signed()), &[0xeb]),
      [0x0f, 0x84, a, b, c, d, ..] => {
         (6, i32::from_le_bytes([*a, *b, *c, *d]) as isize, &[0x90, 0xe9])
      },
      _ => return None,
   };
   Some((at.checked_add(len)?.checked_add_signed(displacement)?, patch))
}

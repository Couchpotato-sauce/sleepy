//! Verifies the two reaction menus that need still-image previews.
//!
//! The shared source builder can serve both menus and other surfaces. Select
//! PNG only for callers in the quick reaction strip and Add Reaction list.
//! Disable animation at those menus' icon calls, not in the shared builder.

use phoenix_hook::{
   image::{BuildId, Image},
   x86::call_target,
};

use super::LINUX_2334_BUILD_ID;
use crate::Found;

const PREVIEW: usize = 0x0ee1_6889;
const SITE: usize = 0x0ee1_68d4;
const WEBP_BUILDER: usize = 0x18c4_d5fb;
const PNG_BUILDER: usize = 0x18c5_0953;
const PNG_FORMAT_LOAD: usize = 0x18c5_09c9;
const PNG_FORMAT: usize = 0x028a_83e9;
const QUICK: usize = 0x0cb5_3b9f;
const QUICK_PREVIEW_CALL: usize = 0x0cb5_3c69;
const ADD_PREVIEW: usize = 0x0cb5_ff29;
const ADD_PREVIEW_CALL: usize = 0x0cb6_00e2;
const CALL_LEN: usize = 6;

// The entry saves five registers and reserves 0xa0 bytes. The custom branch
// keeps that stack layout and initializes {48 px, 1.0 scale, ...} in r8.
// The Unicode branch skips the patch and keeps its native source path.
const PREVIEW_TO_SITE: [u8; SITE - PREVIEW] = [
   0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0xa0, 0, 0, 0, 0x49, 0x89,
   0xf6, 0x48, 0x89, 0xfb, 0x80, 0x3e, 0, 0x74, 0x6f, 0x89, 0xd5, 0x4d, 0x8b, 0x7e, 0x08, 0x4c,
   0x8d, 0x64, 0x24, 0x30, 0x4c, 0x89, 0xe7, 0x48, 0x89, 0xce, 0xff, 0x15, 0x4e, 0x56, 0xed,
   0x0b, 0x41, 0x22, 0x6e, 0x48, 0x48, 0xb8, 0x30, 0, 0, 0, 0, 0, 0x80, 0x3f, 0x49, 0x89, 0xe0,
   0x49, 0x89, 0, 0x66, 0x41, 0x83, 0x60, 0x08, 0,
];
// movzx ecx,bpl; lea rdi,[rsp+18h]; mov rsi,r12; mov rdx,r15; call [rip+disp32]
const STOCK: [u8; 21] = [
   0x40, 0x0f, 0xb6, 0xcd, 0x48, 0x8d, 0x7c, 0x24, 0x18, 0x4c, 0x89, 0xe6, 0x4c, 0x89, 0xfa,
   0xff, 0x15, 0x07, 0x42, 0xee, 0x0b,
];
const CALL_OFFSET: usize = STOCK.len() - CALL_LEN;
// The return slot is converted into the same owned SharedString as before.
const CONTINUATION: &[u8] = &[0x48, 0x89, 0xe7, 0x48, 0x8d, 0x74, 0x24, 0x18, 0xe8, 0xfb, 0x75, 0x17, 0];
// PNG takes the size pointer in rcx, not r8. rdi, rsi, and rdx have the
// same String out-pointer, CDN config, and numeric ID as the WebP adapter.
const PNG_HEAD: &[u8] = &[
   0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x48, 0x49, 0x89, 0xce, 0x49, 0x89,
   0xf7, 0x48, 0x89, 0xfb, 0x4c, 0x8d, 0x64, 0x24, 0x10, 0x49, 0x89, 0x14, 0x24,
];
const PNG_LEA: &[u8] = &[0x48, 0x8d, 0x35, 0x19, 0x7a, 0xc5, 0xe9];
const PNG_TEMPLATE: &[u8] = b"\xc0\x08/emojis/\xc0\x0a.png?size=\xc0\x00";

const RENDER: usize = 0x0ee1_4b8a;
const ANIMATION_FLAGS: usize = 0x0ee1_4bb8;
const ANIMATION_SETTER: usize = 0x0ecd_2a82;
const ANIMATION_SETTER_CALL: usize = 0x0ecd_2a94;
const ANIMATION_PROPS: usize = 0x0e66_a421;
const ANIMATION_STORE: usize = 0x0e66_a43c;
// Includes mov ebp,r8d (the caller's animation-enable bit).
const RENDER_HEAD: &[u8] = &[
   0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x40, 0x06, 0, 0,
   0x4d, 0x89, 0xce, 0x44, 0x89, 0xc5, 0x49, 0x89, 0xcf,
];
// Load the emoji's animated/custom bits, AND with the surface's enable bit,
// and pass the result in edx to the image element's animation setter.
const FLAGS_AND_CALL: &[u8] = &[
   0x41, 0x8a, 0x47, 0x48, 0x41, 0x22, 0x07, 0x40, 0x20, 0xe8, 0x0f, 0xb6, 0xd0, 0x48, 0x8d, 0x7c,
   0x24, 0x58, 0x4c, 0x89, 0xe6, 0xff, 0x15, 0x45, 0x83, 0xfc, 0x0b,
];
const SETTER_OFFSET: usize = FLAGS_AND_CALL.len() - CALL_LEN;
const SETTER_CALL: &[u8] = &[0xff, 0x15, 0xde, 0x2f, 0x18, 0x0c];
// mov cl, [r15]; mov [rax+1beh], cl
const PROPS_STORE: &[u8] = &[0x41, 0x8a, 0x0f, 0x88, 0x88, 0xbe, 0x01, 0x00, 0x00];

// Argument instructions through each menu's call. Only the r8d setup at
// the start of each sequence changes. The shared renderer stays stock.
const QUICK_RENDER_ARGS: &[u8] = &[0x6a, 0x01, 0x41, 0x58, 0x4c, 0x8b, 0x4c, 0x24, 0x50];
const ADD_RENDER_ARGS_A: &[u8] = &[
   0x44, 0x0f, 0xb6, 0x00, 0x41, 0x83, 0xf0, 0x01, 0x4c, 0x89, 0xf7, 0x4c, 0x89, 0xfe, 0x4c, 0x89,
   0xea, 0x48, 0x8d, 0x4b, 0x98, 0x4c, 0x8b, 0x4c, 0x24, 0x40,
];
const ADD_RENDER_ARGS_B: &[u8] = &[
   0x44, 0x0f, 0xb6, 0x00, 0x41, 0x83, 0xf0, 0x01, 0x4c, 0x89, 0xf7, 0x4c, 0x89, 0xfe, 0x48, 0x89,
   0xea, 0x48, 0x8d, 0x4b, 0x98, 0x4c, 0x8b, 0x4c, 0x24, 0x20,
];
// xor r8d,r8d, padded to the length of push/pop or movzx/xor.
const STILL_QUICK: &[u8] = &[0x45, 0x31, 0xc0, 0x90];
const STILL_ADD: &[u8] = &[0x45, 0x31, 0xc0, 0x90, 0x90, 0x90, 0x90, 0x90];

#[derive(Clone, Copy, Debug)]
pub struct ReactionImagePatch {
   pub at: usize,
   pub png_builder: usize,
   pub still: [(usize, &'static [u8]); 3],
}

impl ReactionImagePatch {
   /// The preview caller's return address, relative to rsp in the selector.
   /// The selector's call adds one more slot below the checked preview frame.
   pub const CALLER_FROM_SP: usize = 0xa0 + 5 * 8 + 8;
   /// Address deltas from the native return PC on entry to the selector.
   pub const QUICK_DELTA: isize = from_return(QUICK_PREVIEW_CALL + CALL_LEN);
   pub const ADD_DELTA: isize = from_return(ADD_PREVIEW_CALL + CALL_LEN);
   pub const WEBP_DELTA: isize = from_return(WEBP_BUILDER);
   pub const PNG_DELTA: isize = from_return(PNG_BUILDER);

   /// Keep the native rdi/rsi setup, then call the loader's selector through
   /// r11. The call ends at the original return PC, including for unwinding.
   #[must_use]
   pub fn source_call(selector: usize) -> [u8; STOCK.len()] {
      let mut bytes = [0; STOCK.len()];
      bytes[..8].copy_from_slice(&STOCK[4..12]);
      bytes[8..10].copy_from_slice(&[0x49, 0xbb]); // movabs r11, selector
      bytes[10..18].copy_from_slice(&(selector as u64).to_le_bytes());
      bytes[18..].copy_from_slice(&[0x41, 0xff, 0xd3]); // call r11
      bytes
   }
}

const fn from_return(at: usize) -> isize {
   at.cast_signed() - (SITE + STOCK.len()).cast_signed()
}

/// The verified Linux 2334 preview selector site and three menu animation
/// arguments, or a miss for any other ABI.
pub fn reaction_image_thumbnail(image: &Image<'_>) -> Found<ReactionImagePatch> {
   if image.build_id.as_ref().map(BuildId::as_bytes) != Some(&LINUX_2334_BUILD_ID)
      || image.eh_frame_hdr.is_none() || image.pointer_width != 8
   {
      return Err("no verified reaction preview for this build".to_owned());
   }
   let base = image.segments.iter().map(|segment| segment.addr).min().ok_or("no image base")?;
   let (at, png_builder) = source_site(image, base).ok_or("reaction source builder changed")?;
   let still = still_sites(image, base).ok_or("reaction menu callers or animation setter changed")?;
   Ok(ReactionImagePatch { at, png_builder, still })
}

fn source_site(image: &Image<'_>, base: usize) -> Option<(usize, usize)> {
   let at = base.checked_add(SITE)?;
   let next = at.checked_add(STOCK.len())?;
   let (start, end) = image.function_bounds(at)?;
   let call = at.checked_add(CALL_OFFSET)?;
   if start != base.checked_add(PREVIEW)? || next.checked_add(CONTINUATION.len())? > end
      || !image.is_code(at)
      || image.read(start, PREVIEW_TO_SITE.len())? != PREVIEW_TO_SITE
      || image.read(at, STOCK.len())? != STOCK
      || call_target(image, &STOCK[CALL_OFFSET..], call)? != (CALL_LEN, base.checked_add(WEBP_BUILDER)?)
      || image.read(next, CONTINUATION.len())? != CONTINUATION
   {
      return None;
   }
   menu_call(image, base, QUICK, QUICK_PREVIEW_CALL, &[], start)?;
   menu_call(image, base, ADD_PREVIEW, ADD_PREVIEW_CALL, &[], start)?;

   let png_builder = base.checked_add(PNG_BUILDER)?;
   let format_load = base.checked_add(PNG_FORMAT_LOAD)?;
   let (png_start, png_end) = image.function_bounds(png_builder)?;
   if png_start != png_builder || format_load.checked_add(PNG_LEA.len())? > png_end
      || !image.is_code(png_builder) || image.read(png_builder, PNG_HEAD.len())? != PNG_HEAD
      || image.read(format_load, PNG_LEA.len())? != PNG_LEA
      || image.read(base.checked_add(PNG_FORMAT)?, PNG_TEMPLATE.len())? != PNG_TEMPLATE
   {
      return None;
   }
   Some((at, png_builder))
}

fn menu_call(
   image: &Image<'_>, base: usize, function: usize, call: usize, args: &[u8], target: usize,
) -> Option<usize> {
   let call = base.checked_add(call)?;
   let at = call.checked_sub(args.len())?;
   let (start, end) = image.function_bounds(call)?;
   let code = image.read(call, CALL_LEN)?;
   if start != base.checked_add(function)? || at < start || call.checked_add(CALL_LEN)? >= end
      || !image.is_code(call)
      || (!args.is_empty() && image.read(at, args.len())? != args)
      || !code.starts_with(&[0xff, 0x15]) || call_target(image, code, call)? != (CALL_LEN, target)
   {
      return None;
   }
   Some(at)
}

fn still_sites(image: &Image<'_>, base: usize) -> Option<[(usize, &'static [u8]); 3]> {
   let at = base.checked_add(ANIMATION_FLAGS)?;
   let (start, end) = image.function_bounds(at)?;
   let (setter, setter_call) = (base.checked_add(ANIMATION_SETTER)?, base.checked_add(ANIMATION_SETTER_CALL)?);
   let setter_end = setter_call.checked_add(SETTER_CALL.len())?;
   let store = base.checked_add(ANIMATION_STORE)?;
   let props = base.checked_add(ANIMATION_PROPS)?;
   let store_end = store.checked_add(PROPS_STORE.len())?;
   if start != base.checked_add(RENDER)? || at.checked_add(FLAGS_AND_CALL.len())? > end
      || !image.is_code(at)
      || image.read(start, RENDER_HEAD.len())? != RENDER_HEAD
      || image.read(at, FLAGS_AND_CALL.len())? != FLAGS_AND_CALL
      || call_target(image, &FLAGS_AND_CALL[SETTER_OFFSET..], at.checked_add(SETTER_OFFSET)?)? != (CALL_LEN, setter)
      || !image.function_bounds(setter_call).is_some_and(|(start, end)| start == setter && setter_end <= end)
      || image.read(setter_call, SETTER_CALL.len())? != SETTER_CALL
      || call_target(image, SETTER_CALL, setter_call)? != (CALL_LEN, props)
      || !image.function_bounds(store).is_some_and(|(start, end)| start == props && store_end <= end)
      || image.read(store, PROPS_STORE.len())? != PROPS_STORE
   {
      return None;
   }
   Some([
      (menu_call(image, base, QUICK, 0x0cb5_3e48, QUICK_RENDER_ARGS, start)?, STILL_QUICK),
      (menu_call(image, base, 0x0cb5_4943, 0x0cb5_4ae2, ADD_RENDER_ARGS_A, start)?, STILL_ADD),
      (menu_call(image, base, 0x0cb5_4b91, 0x0cb5_4d58, ADD_RENDER_ARGS_B, start)?, STILL_ADD),
   ])
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn source_call_preserves_the_native_args_and_return_address() {
      let at = 0x5500_0000_0000 + SITE;
      let selector = 0x7f21_1234_5678usize;
      let bytes = ReactionImagePatch::source_call(selector);
      let lines = phoenix_hook::x86::disasm(&bytes, at, usize::MAX);
      assert_eq!(&bytes[..8], &STOCK[4..12]);
      assert_eq!(lines[2].text, "mov r11,7F2112345678h");
      assert_eq!(lines[3].text, "call r11");
      assert_eq!(lines[3].addr + lines[3].len, at + STOCK.len());
   }

   #[test]
   fn still_mode_changes_only_the_flag_argument() {
      for (patch, args) in [
         (STILL_QUICK, QUICK_RENDER_ARGS), (STILL_ADD, ADD_RENDER_ARGS_A), (STILL_ADD, ADD_RENDER_ARGS_B),
      ] {
         let mut code = args.to_vec();
         code[..patch.len()].copy_from_slice(patch);
         let ops = phoenix_hook::x86::disasm(&code, 0, usize::MAX);
         assert_eq!(ops[0].text, "xor r8d,r8d");
         assert!(ops[1..].iter().take_while(|op| op.addr < patch.len()).all(|op| op.text == "nop"));
         assert_eq!(&code[patch.len()..], &args[patch.len()..]);
      }
   }
}

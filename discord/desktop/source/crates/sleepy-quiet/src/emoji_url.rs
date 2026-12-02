//! Uses still-image previews only in the quick reaction strip and Add Reaction.

use phoenix_hook::image::Image;
use phoenix_sigs::desktop::ReactionImagePatch;

/// The verified custom branch calls here with its native return address. Use
/// deltas from that address so both the caller test and the builder addresses
/// work with ASLR and need no mutable state.
///
/// # Safety
///
/// Only callable from the guarded preview site. rdi, rsi, and r8 are already
/// set. Complete the URL builder's arguments and tail-jump with the original
/// stack, callee-saved registers, and call return PC (including for unwinding).
#[unsafe(naked)]
unsafe extern "C" fn select_preview_builder() {
   core::arch::naked_asm!(
      ".cfi_startproc",
      "mov r11, [rsp]",
      "mov r10, [rsp + {caller}]",
      "sub r10, r11",
      "mov rdx, r15",
      "cmp r10, {quick}",
      "je 2f",
      "cmp r10, {add}",
      "je 2f",
      "movzx ecx, bpl",
      "lea r11, [r11 + {webp}]",
      "jmp r11",
      "2:",
      "mov rcx, r8",
      "lea r11, [r11 + {png}]",
      "jmp r11",
      ".cfi_endproc",
      caller = const ReactionImagePatch::CALLER_FROM_SP,
      quick = const ReactionImagePatch::QUICK_DELTA,
      add = const ReactionImagePatch::ADD_DELTA,
      webp = const ReactionImagePatch::WEBP_DELTA,
      png = const ReactionImagePatch::PNG_DELTA,
   );
}

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_EMOJI_STATIC").is_some() {
      return;
   }
   let patch = match phoenix_sigs::desktop::reaction_image_thumbnail(image) {
      Ok(patch) => patch,
      Err(err) => {
         log::warn!("reaction images: {err}");
         return;
      },
   };
   let call = ReactionImagePatch::source_call(select_preview_builder as *const () as usize);
   let [quick, add_a, add_b] = patch.still;
   let writes = [(patch.at, call.as_slice()), quick, add_a, add_b];
   // SAFETY: the locator checks every site, its arguments, and its target
   // against the exact host build. No host thread can run these sites yet.
   // Prepare every page before changing either the sources or icon modes.
   match unsafe { image.write_code_batch(&writes) } {
      Ok(()) => log::info!("reaction images: still PNG thumbnails in reaction menus only"),
      Err(err) => log::warn!("reaction images: {err}"),
   }
}

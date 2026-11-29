//! Turns off Discord's voice-channel hoisting experiment.
//!
//! The experiment reorders the channel list so the voice channel you are in
//! sits at the top. It is a guild experiment, not the per-guild
//! `channel_hoisting` setting, so clearing the setting does not stop it. The
//! client reads the treatment through one generated evaluator; making that
//! evaluator report no treatment leaves the feature off without touching the
//! channel list itself.

use phoenix_hook::image::Image;

/// The experiment id as the client spells it. The evaluator loads this
/// literal, which is what identifies the function below.
const EXPERIMENT: &[u8] = b"2025-12_voice_channel_hoisting";

/// `push rbx; sub rsp, 0x90; mov r8, rsi; mov rsi, rdi;
/// lea rdx, [rip + disp]`. The displacement is checked separately because the
/// literal's address moves with the image.
const EVALUATOR: &[u8] = &[
   0x53, 0x48, 0x81, 0xEC, 0x90, 0x00, 0x00, 0x00, 0x49, 0x89, 0xF0, 0x48, 0x89, 0xFE, 0x48, 0x8D,
   0x15,
];

/// `xor eax, eax; xor edx, edx; ret` reports the untreated `(false, false)`
/// pair. The prologue is never executed, so no stack frame needs unwinding.
const NO_TREATMENT: [u8; 5] = [0x31, 0xC0, 0x31, 0xD2, 0xC3];

pub fn install(image: &Image<'static>) {
   let hits = crate::locs::find_bytes(image, "scan:voice-hoisting-eval", EVALUATOR);
   let func = hits.into_iter().find(|&func| {
      if !image.is_function(func) {
         return false;
      }
      let Some(disp) = image.read(func + 17, 4) else {
         return false;
      };
      let literal = (func + 21)
         .wrapping_add_signed(i32::from_le_bytes(disp.try_into().unwrap_or_default()) as isize);
      image.read(literal, EXPERIMENT.len()) == Some(EXPERIMENT)
   });
   let Some(func) = func else {
      log::warn!("hoisting: evaluator not found");
      return;
   };
   // SAFETY: the signature and the literal are checked above, and this runs
   // from the constructor before Discord's threads. The five bytes replace
   // the started prologue; the evaluator returns a register pair, so no
   // hidden result pointer is involved.
   match unsafe { image.write_code(func, &NO_TREATMENT) } {
      Ok(()) => log::info!("hoisting: voice channel experiment disabled @ {func:#x}"),
      Err(err) => log::warn!("hoisting: evaluator: {err}"),
   }
}

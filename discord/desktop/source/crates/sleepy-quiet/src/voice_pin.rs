//! Stops the joined voice channel from being force-added to the channel list's
//! active candidate set on Phoenix 2.0.101081.
//!
//! The native channel-list producer builds each section from a candidate
//! vector. It includes a channel when the store marks it active or when the
//! channel id matches the joined voice channel; the joined copy is emitted in
//! a hoisted section, which makes the row appear pinned above its category.
//! The producer compares the joined id at this site:
//!
//! ```text
//! mov rax, [rsp+0x4a0]      ; joined channel id
//! cmp rax, [r14+0x58]       ; channel id
//! jz  push_joined           ; stock: force the joined copy
//! jmp continue              ; ordinary path
//! ```
//!
//! Replacing the conditional jump with two NOPs makes the joined copy follow
//! the ordinary path, so it remains in its category and is not added to the
//! hoisted set. The ordinary active-channel predicate is untouched.
//!
//! Set `SLEEPY_NO_VOICE_PIN=1` to keep the stock jump.

use phoenix_hook::image::Image;

/// Virtual address of the joined-channel conditional jump.
const SITE: usize = 0x1588_85ff;
/// Virtual address of the enclosing channel-list producer entry.
const FUNCTION: usize = 0x1588_79bb;
/// The 16 bytes ending at the conditional jump: the id load, compare, `jz`
/// and the ordinary-path `jmp`.
const STOCK: [u8; 16] = [
   0x48, 0x8b, 0x84, 0x24, 0xa0, 0x04, 0x00, 0x00, 0x49, 0x3b, 0x46, 0x58, 0x74, 0xb7, 0xeb, 0xcb,
];
/// Two NOPs: fall through to the ordinary-path jump.
const PATCH: [u8; 2] = [0x90, 0x90];

/// Installs the joined-channel patch when the exact producer shape is present.
pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_VOICE_PIN").is_some() {
      return;
   }
   if !phoenix_sigs::desktop::is_101081(image) {
      return;
   }
   let Some(base) = image.segments.iter().map(|segment| segment.addr).min() else {
      log::warn!("voice pin: no image base; leaving the stock jump");
      return;
   };
   let site = base.wrapping_add(SITE);
   let function = base.wrapping_add(FUNCTION);
   let bounds = image.function_bounds(site);
   if bounds.map(|(start, _)| start) != Some(function) {
      log::warn!("voice pin: producer bounds {bounds:?} changed; leaving the stock jump");
      return;
   }
   if !image.is_code(site) || image.read(site - 0x0c, STOCK.len()) != Some(&STOCK) {
      log::warn!("voice pin: joined-check bytes changed; leaving the stock jump");
      return;
   }
   // SAFETY: the exact build, enclosing function, code mapping and surrounding
   // bytes are checked above. The 2-byte write replaces a conditional jump with
   // two NOPs, keeps instruction lengths, and runs in the constructor before
   // Discord starts its threads.
   match unsafe { image.write_code(site, &PATCH) } {
      Ok(()) => log::info!("voice pin: joined-channel hoist disabled @ {site:#x}"),
      Err(err) => log::warn!("voice pin: {err}"),
   }
}

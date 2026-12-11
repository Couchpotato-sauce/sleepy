//! Omits the Guild Powerups sidebar header on Phoenix 2.0.101441 when
//! `declutter.serverBoost` is on, so hiding the boost rows does not leave an
//! empty header row.
//!
//! The section renderer tests its optional header at `+0x14c`; the stock
//! branch jumps to the renderer's own no-header path. The write is gated on
//! the exact build, function, preceding compare and branch bytes. It runs at
//! startup, so the setting takes effect on the next launch.
//!
//! Set `SLEEPY_NO_BOOST_HEADER=1` to keep the stock header.

use phoenix_hook::image::Image;

use crate::config;

const FUNCTION: (usize, usize) = (0x0d8a_bd54, 0x0d8a_c84b);
const SITE: usize = 0x0d8a_bfd7;
/// `cmp byte ptr [r15+14Ch], 0`, immediately before the branch.
const COMPARE: [u8; 8] = [0x41, 0x80, 0xbf, 0x4c, 0x01, 0x00, 0x00, 0x00];
/// `je 0xD8AC0AF`, the renderer's no-header path.
const STOCK: [u8; 6] = [0x0f, 0x84, 0xd2, 0x00, 0x00, 0x00];
/// `jmp 0xD8AC0AF; nop`.
const PATCH: [u8; 6] = [0xe9, 0xd3, 0x00, 0x00, 0x00, 0x90];

/// Installs the no-header branch when the exact shape is present.
pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_HEADER").is_some()
      || !phoenix_sigs::desktop::is_101441(image)
      || !config::get().declutter.server_boost
   {
      return;
   }
   let Some(base) = image.segments.iter().map(|segment| segment.addr).min() else {
      log::warn!("boost header: no image base; leaving the stock header");
      return;
   };
   let (Some(site), Some(bounds), Some(compare)) = (
      base.checked_add(SITE),
      base
         .checked_add(FUNCTION.0)
         .zip(base.checked_add(FUNCTION.1)),
      site_at(base, SITE, COMPARE.len()),
   ) else {
      log::warn!("boost header: address overflowed; leaving the stock header");
      return;
   };
   if image.function_bounds(site) != Some(bounds)
      || !image.is_code(site)
      || image.read(compare, COMPARE.len()) != Some(&COMPARE[..])
      || image.read(site, STOCK.len()) != Some(&STOCK[..])
   {
      log::warn!("boost header: bytes changed @ {site:#x}; leaving the stock header");
      return;
   }
   // SAFETY: exact build, function, compare and branch bytes are checked; the
   // six-byte write keeps the following instruction boundary.
   match unsafe { image.write_code(site, &PATCH) } {
      Ok(()) => log::info!("boost header: section header skipped @ {site:#x}"),
      Err(err) => log::warn!("boost header: write failed @ {site:#x}: {err}"),
   }
}

fn site_at(base: usize, rva: usize, len: usize) -> Option<usize> {
   base.checked_add(rva)?.checked_sub(len)
}

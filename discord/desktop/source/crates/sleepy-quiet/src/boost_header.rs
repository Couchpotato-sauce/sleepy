//! Omits the Guild Powerups sidebar header on Phoenix 2.0.101605 when
//! `declutter.serverBoost` is on, so hiding the boost rows does not leave an
//! empty header row.
//!
//! The section renderer tests its optional header by calling the header check
//! and branches to the renderer's own no-header path. The write is gated on
//! the exact build, function, preceding test and branch bytes. It runs at
//! startup, so the setting takes effect on the next launch.
//!
//! Set `SLEEPY_NO_BOOST_HEADER=1` to keep the stock header.

use phoenix_hook::image::Image;

use crate::config;

const FUNCTION: (usize, usize) = (0x1049_18dc, 0x1049_209a);
const SITE: usize = 0x1049_1da4;
/// `test eax, eax`, immediately before the branch.
const COMPARE: [u8; 2] = [0x85, 0xc0];
/// `jne 0x10491e17`, the renderer's no-header path.
const STOCK: [u8; 2] = [0x75, 0x71];
/// `jmp 0x10491e17`.
const PATCH: [u8; 2] = [0xeb, 0x71];

/// Installs the no-header branch when the exact shape is present.
pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_HEADER").is_some()
      || !phoenix_sigs::desktop::is_101605(image)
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
   // two-byte write replaces the branch in place.
   match unsafe { image.write_code(site, &PATCH) } {
      Ok(()) => log::info!("boost header: section header skipped @ {site:#x}"),
      Err(err) => log::warn!("boost header: write failed @ {site:#x}: {err}"),
   }
}

fn site_at(base: usize, rva: usize, len: usize) -> Option<usize> {
   base.checked_add(rva)?.checked_sub(len)
}

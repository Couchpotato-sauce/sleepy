//! Omits the Guild Powerups sidebar header on the desktop target when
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

const FUNCTION: (usize, usize) = (0x11da_c396, 0x11da_cb54);
const SITE: usize = 0x11da_c85e;
/// `test eax, eax`, immediately before the branch.
const COMPARE: [u8; 2] = [0x85, 0xc0];
/// `jne` to the renderer's no-header path.
const STOCK: [u8; 2] = [0x75, 0x71];
/// `jmp` to the renderer's no-header path.
const PATCH: [u8; 2] = [0xeb, 0x71];

fn verify(image: &Image<'_>) -> Option<usize> {
   if !phoenix_sigs::desktop::is_target(image) {
      return None;
   }
   let base = image.segments.iter().map(|segment| segment.addr).min()?;
   let site = base.checked_add(SITE)?;
   let bounds = base
      .checked_add(FUNCTION.0)
      .zip(base.checked_add(FUNCTION.1))?;
   let compare = site_at(base, SITE, COMPARE.len())?;
   if image.function_bounds(site) != Some(bounds)
      || !image.is_code(site)
      || image.read(compare, COMPARE.len()) != Some(&COMPARE[..])
      || image.read(site, STOCK.len()) != Some(&STOCK[..])
   {
      return None;
   }
   Some(site)
}

/// Installs the no-header branch when the exact shape is present.
pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_HEADER").is_some()
      || !config::get().declutter.server_boost
   {
      return;
   }
   let Some(site) = verify(image) else {
      log::warn!("boost header: bytes changed; leaving the stock header");
      return;
   };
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

#[cfg(test)]
mod tests {
   #[cfg(feature = "file-bench")]
   #[test]
   fn real_elf_verifies_boost_header_site_and_rejects_drift() {
      use super::{COMPARE, STOCK, verify};
      use phoenix_hook::image::Image;

      fn flip(image: &mut Image<'_>, at: usize) {
         let segment = image.segments.iter_mut().find(|s| s.contains(at)).unwrap();
         segment.bytes.owned_mut().unwrap()[at - segment.addr] ^= 1;
      }

      let Some(path) = std::env::var_os("SLEEPY_LOCATOR_BENCH") else {
         return;
      };
      let data = std::fs::read(&path).unwrap();
      let mut image = phoenix_sigs::file::BinaryFile::parse(path.to_str().unwrap(), &data)
         .unwrap()
         .image;
      let site = verify(&image).expect("boost header site");
      assert_eq!(image.read(site, STOCK.len()), Some(&STOCK[..]));
      assert_eq!(image.read(site - COMPARE.len(), COMPARE.len()), Some(&COMPARE[..]));
      for at in [site, site - COMPARE.len(), site - COMPARE.len() + 1] {
         flip(&mut image, at);
         assert!(verify(&image).is_none(), "accepted drift at {at:#x}");
         flip(&mut image, at);
      }
      assert_eq!(verify(&image), Some(site));
      // Simulate the runtime load bias used by the file image.
      const BIAS: usize = 0x5555_0000_0000;
      for segment in &mut image.segments {
         segment.addr += BIAS;
      }
      image.eh_frame_hdr = image.eh_frame_hdr.map(|addr| addr + BIAS);
      assert_eq!(verify(&image), Some(site + BIAS));
      image.build_id = None;
      assert!(verify(&image).is_none());
   }
}

//! Verified, image-relative instruction edits for the 101605 desktop UI.
//! These short, fixed recipes are checked on every start, even with a warm cache.

use phoenix_hook::image::Image;

pub(super) struct Site {
   pub function: (usize, usize),
   pub at: usize,
   pub stock: &'static [u8],
   pub patch: &'static [u8],
}

pub(super) struct Recipe {
   pub name: &'static str,
   pub opt_out: &'static str,
   pub sites: &'static [Site],
   pub anchors: &'static [(usize, &'static [u8])],
   pub pointers: &'static [(usize, usize)],
}

impl Recipe {
   fn locate(&self, image: &Image<'_>) -> Option<Vec<(usize, &'static [u8])>> {
      if image.pointer_width != 8 || !phoenix_sigs::desktop::is_101605(image) {
         return None;
      }
      let base = image.segments.iter().map(|segment| segment.addr).min()?;
      let address = |rva| base.checked_add(rva);
      for &(slot, target) in self.pointers {
         if image.read_usize(address(slot)?)? != address(target)? {
            return None;
         }
      }
      for &(rva, bytes) in self.anchors {
         if image.read(address(rva)?, bytes.len())? != bytes {
            return None;
         }
      }
      let mut writes = Vec::with_capacity(self.sites.len());
      for site in self.sites {
         let at = address(site.at)?;
         let bounds = (address(site.function.0)?, address(site.function.1)?);
         let end = at.checked_add(site.stock.len())?;
         if site.stock.is_empty()
            || site.stock.len() != site.patch.len()
            || end > bounds.1
            || !image.is_code(at)
            || !image.is_code(end - 1)
            || image.function_bounds(at)? != bounds
            || image.read(at, site.stock.len())? != site.stock
         {
            return None;
         }
         writes.push((at, site.patch));
      }
      Some(writes)
   }

   pub(super) fn install(&self, image: &Image<'static>) {
      if std::env::var_os(self.opt_out).is_some() {
         return;
      }
      let Some(writes) = self.locate(image) else {
         log::warn!("{} failed verification, leaving stock code", self.name);
         return;
      };
      // SAFETY: prepare runs before host threads start. locate checked every
      // complete instruction span and its function, with no live byte borrows
      // retained. All writes in this independent recipe are submitted together.
      match unsafe { image.write_code_batch(&writes) } {
         Ok(()) => log::info!("{} installed", self.name),
         Err(err) => log::warn!("{} patch failed: {err}", self.name),
      }
   }
}

#[cfg(test)]
mod tests {
   use crate::{channel_fix::SIDEBAR, mute_scroll::MENU};

   #[test]
   fn sites_are_disjoint_and_fit_the_verified_functions() {
      let mut ranges = Vec::new();
      for site in SIDEBAR.sites.iter().chain(MENU.sites) {
         let span = site.at..site.at + site.stock.len();
         assert!(!span.is_empty());
         assert_eq!(site.patch.len(), span.len());
         assert!(site.function.0 <= span.start && span.end <= site.function.1);
         ranges.push(span);
      }
      ranges.sort_by_key(|r| r.start);
      assert!(ranges.windows(2).all(|pair| pair[0].end <= pair[1].start));
   }

   #[cfg(feature = "file-bench")]
   #[test]
   fn real_elf_accepts_only_the_verified_recipes() {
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
      for (recipe, independent) in [(&SIDEBAR, &MENU), (&MENU, &SIDEBAR)] {
         assert_eq!(recipe.locate(&image).unwrap().len(), recipe.sites.len());
         for at in recipe
            .sites
            .iter()
            .map(|s| s.at + s.stock.len() - 1)
            .chain(recipe.anchors.iter().map(|&(at, _)| at))
            .chain(recipe.pointers.iter().map(|&(at, _)| at))
         {
            flip(&mut image, at);
            assert!(recipe.locate(&image).is_none(), "accepted drift at {at:#x}");
            assert!(independent.locate(&image).is_some());
            flip(&mut image, at);
         }
      }
      let header = image.eh_frame_hdr.take();
      assert!(SIDEBAR.locate(&image).is_none() && MENU.locate(&image).is_none());

      // Simulate the runtime load bias. The unwind table is PC-relative,
      // but every guarded GOT and vtable slot needs an absolute relocation.
      const BIAS: usize = 0x5555_0000_0000;
      for &(slot, target) in SIDEBAR.pointers.iter().chain(MENU.pointers) {
         let seg = image
            .segments
            .iter_mut()
            .find(|s| s.contains(slot))
            .unwrap();
         let offset = slot - seg.addr;
         seg.bytes.owned_mut().unwrap()[offset..offset + 8]
            .copy_from_slice(&(target + BIAS).to_le_bytes());
      }
      for seg in &mut image.segments {
         seg.addr += BIAS;
      }
      image.eh_frame_hdr = header.map(|addr| addr + BIAS);
      for recipe in [&SIDEBAR, &MENU] {
         let writes = recipe.locate(&image).unwrap();
         for ((addr, bytes), site) in writes.into_iter().zip(recipe.sites) {
            assert_eq!(addr, BIAS + site.at);
            assert_eq!(bytes, site.patch);
         }
      }
      image.build_id = None;
      assert!(SIDEBAR.locate(&image).is_none() && MENU.locate(&image).is_none());
   }
}

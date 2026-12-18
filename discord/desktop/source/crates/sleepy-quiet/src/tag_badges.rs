//! Skips tag UI and tag copies without changing the source user model.

use phoenix_hook::image::Image;

use crate::config;

pub fn install(image: &Image<'static>) {
   if !config::get().declutter.hide_server_tags() {
      return;
   }
   let skips = match phoenix_sigs::desktop::server_tag_badges(image) {
      Ok(skips) => skips,
      Err(err) => {
         log::warn!("server tags: {err}; leaving row builders unchanged");
         return;
      },
   };
   // One batch parses the live mappings once instead of once per site.
   let writes: Vec<(usize, &[u8])> = skips.iter().map(|skip| (skip.at, skip.patch)).collect();
   // SAFETY: every site was checked in this exact image. The writes keep the
   // instruction boundaries and take the host's own no-badge paths. The
   // constructor runs before the host can execute or read these words, and
   // the locator returns no borrowed view of the code.
   match unsafe { image.write_code_batch(&writes) } {
      Ok(()) => {
         for skip in &skips {
            log::info!("server tags: badge skipped in {}", skip.surface);
         }
      },
      Err(err) => log::warn!("server tags: badge patches: {err}"),
   }
}

#[cfg(all(test, feature = "file-bench"))]
mod tests {
   use phoenix_hook::image::Image;

   #[test]
   fn real_elf_verifies_all_server_tag_branches_and_rejects_drift() {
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
      let skips = phoenix_sigs::desktop::server_tag_badges(&image).unwrap();
      assert_eq!(skips.len(), 12);
      for skip in &skips {
         flip(&mut image, skip.at);
         assert!(
            phoenix_sigs::desktop::server_tag_badges(&image).is_err(),
            "accepted drift in {} @ {:#x}",
            skip.surface,
            skip.at
         );
         flip(&mut image, skip.at);
      }

      const BIAS: usize = 0x5555_0000_0000;
      for seg in &mut image.segments {
         seg.addr += BIAS;
      }
      image.eh_frame_hdr = image.eh_frame_hdr.map(|addr| addr + BIAS);
      let rebased = phoenix_sigs::desktop::server_tag_badges(&image).unwrap();
      for (stock, moved) in skips.iter().zip(&rebased) {
         assert_eq!(moved.surface, stock.surface);
         assert_eq!(moved.at, BIAS + stock.at);
         assert_eq!(moved.patch, stock.patch);
      }

      image.build_id = None;
      assert!(phoenix_sigs::desktop::server_tag_badges(&image).is_err());
   }
}

//! Removes the boost/Nitro badge left of the server name in the guild header
//! on the desktop target while `declutter.serverBoost` is on.
//!
//! Two header renderers and the guild rail hover tooltip build the badge: the
//! Favorites header, the sidebar guild header badge component and the leading
//! `GuildBadge` icon in the guild tooltip. The two header renderers select one
//! of four badge arms through a `cmovb` and render a boost/staff/verified badge
//! or their own no-badge arm when the index is zero. Forcing the index to zero
//! takes the no-badge arm, so the component returns `None` and the parent adds
//! no child or layout gap. The tooltip icon builder checks the badge index
//! against `0xff` and branches to its `None` arm; redirecting that branch
//! skips the icon and its reserved gap. The writes run at startup, so the
//! setting takes effect on the next launch.
//!
//! Set `SLEEPY_NO_BOOST_BADGE=1` to keep the stock badge.

use phoenix_hook::image::Image;

use crate::config;

struct Target {
   function: (usize, usize),
   site: usize,
   stock: &'static [u8],
   patch: &'static [u8],
   /// Bytes immediately before the arm select, checked for drift.
   before: (usize, &'static [u8]),
}

// Favorites guild header renderer.
const FAVORITES: Target = Target {
   function: (0x1005_e59c, 0x1005_f9f8),
   site: 0x1005_eabf,
   // `cmovb rax, rcx`, selecting the badge arm index.
   stock: &[0x48, 0x0F, 0x42, 0xC1],
   // `xor eax, eax; nop; nop`, forcing the no-badge arm index.
   patch: &[0x31, 0xC0, 0x90, 0x90],
   before: (
      0x1005_eab1,
      &[
         0x48, 0x0f, 0xba, 0xf9, 0x3f, 0x48, 0x83, 0xf9, 0x04, 0xb8, 0x01, 0x00, 0x00, 0x00,
      ],
   ),
};
// Sidebar guild header badge component.
const SIDEBAR: Target = Target {
   function: (0x122b_3a0f, 0x122b_4b02),
   site: 0x122b_3aec,
   // `cmovb rsi, rcx`, selecting the badge arm index.
   stock: &[0x48, 0x0F, 0x42, 0xF1],
   // `xor esi, esi; nop`, forcing the component's None arm.
   patch: &[0x48, 0x31, 0xF6, 0x90],
   before: (
      0x122b_3ae3,
      &[0x48, 0x83, 0xF9, 0x04, 0xBE, 0x01, 0x00, 0x00, 0x00],
   ),
};
// Guild rail hover tooltip leading `GuildBadge` icon builder.
const TOOLTIP: Target = Target {
   function: (0x0c8f_d1e4, 0x0c8f_d2fc),
   site: 0x0c8f_d222,
   // `cmp $0xff, %bpl; je` (the badge-absent arm).
   stock: &[0x40, 0x80, 0xfd, 0xff, 0x74, 0x56],
   // `jmp` to the badge-absent arm (rel32 +0x57) plus one NOP to fill the 6-byte block.
   patch: &[0xe9, 0x57, 0x00, 0x00, 0x00, 0x90],
   before: (
      0x0c8f_d21a,
      &[0xff, 0x15, 0xc8, 0xa5, 0xcf, 0x0e, 0x89, 0xc5],
   ),
};

fn verify_target(image: &Image<'_>, target: &Target) -> Option<usize> {
   if !phoenix_sigs::desktop::is_target(image) {
      return None;
   }
   let base = image.segments.iter().map(|segment| segment.addr).min()?;
   let site = base.checked_add(target.site)?;
   let start = base.checked_add(target.function.0)?;
   let end = base.checked_add(target.function.1)?;
   let bounds = (start, end);
   let before_at = base.checked_add(target.before.0)?;
   (image.function_bounds(site) == Some(bounds)
      && image.is_code(site)
      && image.read(site, target.stock.len()) == Some(target.stock)
      && image.read(before_at, target.before.1.len()) == Some(target.before.1))
   .then_some(site)
}

fn verify_sites(image: &Image<'_>) -> Option<[(usize, &'static [u8]); 3]> {
   let favorites = verify_target(image, &FAVORITES)?;
   let sidebar = verify_target(image, &SIDEBAR)?;
   let tooltip = verify_target(image, &TOOLTIP)?;
   Some([
      (favorites, FAVORITES.patch),
      (sidebar, SIDEBAR.patch),
      (tooltip, TOOLTIP.patch),
   ])
}

/// Installs the no-badge arms when the exact target shape is present.
pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_BADGE").is_some()
      || !phoenix_sigs::desktop::is_target(image)
      || !config::get().declutter.server_boost
   {
      return;
   }
   let Some(sites) = verify_sites(image) else {
      log::warn!("boost badge: bytes changed; leaving the stock badge");
      return;
   };
   // SAFETY: exact build, function, arm-select and preceding bytes are
   // checked; the writes replace the badge selects in place.
   match unsafe { image.write_code_batch(&sites) } {
      Ok(()) => log::info!(
         "boost badge: header and tooltip badge skipped @ {:#x}, {:#x} and {:#x}",
         sites[0].0,
         sites[1].0,
         sites[2].0
      ),
      Err(err) => log::warn!("boost badge: write failed: {err}"),
   }
}

#[cfg(all(test, feature = "file-bench"))]
mod tests {
   use super::{FAVORITES, SIDEBAR, TOOLTIP, verify_sites, verify_target};

   #[test]
   fn real_elf_verifies_badge_sites_and_rejects_drift() {
      let Some(path) = std::env::var_os("SLEEPY_LOCATOR_BENCH") else {
         return;
      };
      let data = std::fs::read(&path).unwrap();
      let parse = || {
         phoenix_sigs::file::BinaryFile::parse(path.to_str().unwrap(), &data)
            .unwrap()
            .image
      };
      let mut image = parse();
      assert_eq!(verify_sites(&image).unwrap().len(), 3);
      for target in [&FAVORITES, &SIDEBAR, &TOOLTIP] {
         assert_eq!(verify_target(&image, target), Some(target.site));
         for at in [target.site, target.before.0] {
            let (offset, addr) = {
               let segment = image.segments.iter_mut().find(|s| s.contains(at)).unwrap();
               let offset = at - segment.addr;
               segment.bytes.owned_mut().unwrap()[offset] ^= 1;
               (offset, segment.addr)
            };
            assert!(verify_target(&image, target).is_none());
            assert!(verify_sites(&image).is_none());
            let segment = image.segments.iter_mut().find(|s| s.addr == addr).unwrap();
            segment.bytes.owned_mut().unwrap()[offset] ^= 1;
            assert_eq!(verify_target(&image, target), Some(target.site));
         }
         image.build_id = None;
         assert!(verify_target(&image, target).is_none());
         image = parse();
      }
   }

   // Execute the arm-select block with a small stub. Returns the selected
   // jump-table index.
   #[test]
   fn arm_select_patch_forces_the_no_badge_arm() {
      fn run(stock: &[u8], patched: &[u8], favorites: bool, normalized: u64) -> u64 {
         type Select = unsafe extern "C" fn(u64) -> u64;
         let mut code = vec![0x48, 0x89, 0xF9]; // mov rcx, rdi
         if favorites {
            // eax = 1; cmp rcx, 4; selected bytes; ret rax
            code.extend([0xB8, 0x01, 0x00, 0x00, 0x00]);
            code.extend([0x48, 0x83, 0xF9, 0x04]);
            code.extend(if patched.is_empty() { stock } else { patched });
            code.extend([0xC3]);
         } else {
            // esi = 1; cmp rcx, 4; selected bytes; rax = rsi
            code.extend([0xBE, 0x01, 0x00, 0x00, 0x00]);
            code.extend([0x48, 0x83, 0xF9, 0x04]);
            code.extend(if patched.is_empty() { stock } else { patched });
            code.extend([0x48, 0x89, 0xF0, 0xC3]);
         }
         // SAFETY: private executable scratch page for this test only.
         let page = unsafe {
            libc::mmap(
               std::ptr::null_mut(),
               code.len(),
               libc::PROT_READ | libc::PROT_WRITE,
               libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
               -1,
               0,
            )
         };
         assert_ne!(page, libc::MAP_FAILED);
         // SAFETY: copying the stub into the scratch page before sealing RX.
         let f: Select = unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), page.cast(), code.len());
            assert_eq!(
               libc::mprotect(page, code.len(), libc::PROT_READ | libc::PROT_EXEC),
               0
            );
            std::mem::transmute(page)
         };
         // SAFETY: f only reads its argument and returns.
         let out = unsafe { f(normalized) };
         // SAFETY: unmaps the scratch page once.
         assert_eq!(unsafe { libc::munmap(page, code.len()) }, 0);
         out
      }
      for (favorites, stock, patch) in [
         (true, FAVORITES.stock, FAVORITES.patch),
         (false, SIDEBAR.stock, SIDEBAR.patch),
      ] {
         for n in [0_u64, 1, 2, 3, 4, 7, u64::MAX] {
            let expected = if n < 4 { n } else { 1 };
            assert_eq!(run(stock, &[], favorites, n), expected, "stock n={n}");
            assert_eq!(run(stock, patch, favorites, n), 0, "patched n={n}");
         }
      }
      // The tooltip branch skips the badge for every index, including 0xff.
      for index in [0_u8, 1, 2, 3, 0xfe, 0xff] {
         // mov bpl, dil; nop | 6-byte branch site | icon arm | pad | no-badge arm
         let mut code = vec![0x40, 0x88, 0xfd, 0x90];
         assert_eq!(TOOLTIP.stock.len(), 6);
         assert_eq!(TOOLTIP.patch, &[0xe9, 0x57, 0x00, 0x00, 0x00, 0x90]);
         // Same branch shape as the shipped stock, retargeted to the stub's
         // no-badge arm at offset 16 (`je` next=10, rel=6).
         code.extend([0x40, 0x80, 0xfd, 0xff, 0x74, 0x06]);
         code.extend([0xb0, 0x01, 0xc3]); // icon arm: mov al, 1; ret (offset 10)
         code.extend([0x90, 0x90, 0x90]); // pad to offset 16
         code.extend([0xb0, 0x00, 0xc3]); // no-badge arm: mov al, 0; ret
         let mut patched = code.clone();
         // Shipped jump shape, retargeted to offset 16 (`jmp` next=9, rel=7).
         patched[4..10].copy_from_slice(&[0xe9, 0x07, 0x00, 0x00, 0x00, 0x90]);
         type Branch = unsafe extern "C" fn(u8) -> u8;
         let run_code = |bytes: &[u8]| {
            // SAFETY: private executable scratch page for this test only.
            let page = unsafe {
               libc::mmap(
                  std::ptr::null_mut(),
                  bytes.len(),
                  libc::PROT_READ | libc::PROT_WRITE,
                  libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                  -1,
                  0,
               )
            };
            assert_ne!(page, libc::MAP_FAILED);
            // SAFETY: copying the stub and sealing it RX.
            let f: Branch = unsafe {
               std::ptr::copy_nonoverlapping(bytes.as_ptr(), page.cast(), bytes.len());
               assert_eq!(
                  libc::mprotect(page, bytes.len(), libc::PROT_READ | libc::PROT_EXEC),
                  0
               );
               std::mem::transmute(page)
            };
            // SAFETY: f only reads its argument.
            let out = unsafe { f(index) };
            // SAFETY: unmaps the scratch page once.
            assert_eq!(unsafe { libc::munmap(page, bytes.len()) }, 0);
            out
         };
         assert_eq!(run_code(&code), if index == 0xff { 0 } else { 1 });
         assert_eq!(run_code(&patched), 0);
      }
   }
}

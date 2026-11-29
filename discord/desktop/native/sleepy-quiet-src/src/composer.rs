//! Skips the composer's Nitro gift button at launch.

use phoenix_hook::image::Image;

use crate::config;

/// Replace the conditional jump with `nop; jmp rel32`. Both instructions end
/// at the same address, so the displacement still targets the no-gift path.
const GIFT_SHOWN: [u8; 2] = [0x0F, 0x85];
const GIFT_HIDDEN: [u8; 2] = [0x90, 0xE9];

pub fn install(image: &Image<'static>) {
   if !config::flags().composer_buttons {
      return;
   }
   match crate::locs::composer_gift(image) {
      Ok(site) if image.is_code(site) && image.read(site, 2) == Some(&GIFT_SHOWN[..]) => {
         // SAFETY: the locator checks the no-gift branch and its target.
         // Startup has not run the composer's code yet.
         match unsafe { image.write_code(site, &GIFT_HIDDEN) } {
            Ok(()) => log::info!("composer gift: hidden @ {site:#x}"),
            Err(err) => log::warn!("composer gift: {err}"),
         }
      },
      Ok(site) => log::warn!("composer gift: {site:#x} is not the expected branch"),
      Err(err) => log::warn!("composer gift: {err}, the gift button stays"),
   }
}

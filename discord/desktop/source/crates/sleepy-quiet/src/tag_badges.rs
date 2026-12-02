//! Skips the badge in the Friends and DM rows without changing the user model.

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

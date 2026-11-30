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
   for skip in skips {
      // SAFETY: both sites were checked in this exact image. The write keeps
      // the instruction boundaries and takes the host's own no-badge path.
      // The constructor runs before the host can execute or read these words,
      // and the locator returns no borrowed view of the code.
      match unsafe { image.write_code(skip.at, skip.patch) } {
         Ok(()) => log::info!("server tags: badge skipped in {}", skip.surface),
         Err(err) => log::warn!("server tags: {} badge patch: {err}", skip.surface),
      }
   }
}

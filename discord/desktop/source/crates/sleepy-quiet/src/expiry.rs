//! Removes the Alpha build-expiry killswitch.
//!
//! Phoenix Alpha builds stop connecting and block on "Build expired" 14 days
//! after their build stamp. [`crate::locs::build_expiry`] finds the state
//! function and its own "not expiring" return; this copies that return over
//! the entry, so every consumer of the build stamp reads a build that never
//! expires.
//!
//! Set `SLEEPY_NO_EXPIRY=1` to leave the shipped check in place.

use crate::locs;
use phoenix_hook::image::Image;

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_EXPIRY").is_some() {
      return;
   }
   let found = match locs::build_expiry(image) {
      Ok(found) => found,
      Err(err) => {
         log::warn!("build expiry: {err}, leaving it");
         return;
      },
   };
   let Some(never) = image.read(found.tail, found.len).map(<[u8]>::to_vec) else {
      log::warn!(
         "build expiry: the tail at {:#x} is not mapped, leaving it",
         found.tail
      );
      return;
   };
   if image
      .read(found.state, never.len())
      .is_some_and(|head| head == never.as_slice())
   {
      log::info!("build expiry: already off");
      return;
   }
   // SAFETY: the locator proved `state` is a live function entry and `tail` is
   // its own `xor eax, eax; ret`; the copy keeps the function's ABI and reads
   // nothing relative to its address. This runs from the constructor before
   // Discord's threads.
   match unsafe { image.write_code(found.state, &never) } {
      Ok(()) => log::info!("build expiry: off @ {:#x}", found.state),
      Err(err) => log::error!("build expiry: {err}"),
   }
}

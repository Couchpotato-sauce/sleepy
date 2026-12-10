//! Stops the channel list from scheduling a reveal or reading the joined-row
//! marker on Phoenix 2.0.101368.
//!
//! This is the 101368 equivalent of the 101081 emitter and reveal fixes, not
//! a row-pinning recipe: the producer's hoisted-vector admissions have no
//! 101368 equivalent and are not touched. Each write is checked against the
//! exact build, enclosing function and stock bytes before any change.
//!
//! Set `SLEEPY_NO_CHANNEL_SCROLL=1` (or the historical
//! `SLEEPY_NO_VOICE_PIN=1`) to keep all three stock sites.

use phoenix_hook::image::Image;

struct Site {
   name:     &'static str,
   function: (usize, usize),
   at:       usize,
   stock:    &'static [u8],
   patch:    &'static [u8],
}

const SITES: [Site; 4] = [
   Site {
      name:     "channel-list marker",
      function: (0x0d55_9dbc, 0x0d55_ac48),
      at:       0x0d55_a3da,
      stock:    &[0x45, 0x8a, 0xb4, 0x24, 0xcb, 0x00, 0x00, 0x00],
      patch:    &[0x45, 0x31, 0xf6, 0x90, 0x90, 0x90, 0x90, 0x90],
   },
   Site {
      name:     "channel-list seek",
      function: (0x0d61_2bc4, 0x0d61_2e87),
      at:       0x0d61_2e30,
      stock:    &[0xff, 0x15, 0x5a, 0xb5, 0x6d, 0x0c],
      patch:    &[0x90; 6],
   },
   Site {
      name:     "reveal registration",
      function: (0x0d61_4270, 0x0d61_47f3),
      at:       0x0d61_42dc,
      stock:    &[0x74, 0x50],
      patch:    &[0xeb, 0x50],
   },
   Site {
      name:     "channel-list layout animation",
      function: (0x0d60_7a76, 0x0d60_8a58),
      at:       0x0d60_7f98,
      stock:    &[0xff, 0x15, 0xb2, 0x21, 0x6e, 0x0c],
      patch:    &[0x31, 0xc0, 0x90, 0x90, 0x90, 0x90],
   },
];

/// Installs the three verified channel-list writes when the exact 101368
/// shape is present.
pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_CHANNEL_SCROLL").is_some()
      || std::env::var_os("SLEEPY_NO_VOICE_PIN").is_some()
      || !phoenix_sigs::desktop::is_101368(image)
   {
      return;
   }
   let Some(base) = image.segments.iter().map(|segment| segment.addr).min() else {
      log::warn!("channel scroll: no image base; leaving the stock sites");
      return;
   };
   let mut writes = Vec::with_capacity(SITES.len());
   for site in &SITES {
      let (Some(at), Some(bounds)) = (
         base.checked_add(site.at),
         base
            .checked_add(site.function.0)
            .zip(base.checked_add(site.function.1)),
      ) else {
         log::warn!(
            "channel scroll: {} address overflowed; leaving all stock",
            site.name
         );
         return;
      };
      if image.function_bounds(at) != Some(bounds)
         || !image.is_code(at)
         || image.read(at, site.stock.len()) != Some(site.stock)
      {
         log::warn!(
            "channel scroll: {} bytes changed @ {at:#x}; leaving all stock",
            site.name
         );
         return;
      }
      writes.push((at, site.patch));
   }
   // SAFETY: every exact build, function and stock-byte check passed above;
   // each write keeps the original instruction boundaries.
   match unsafe { image.write_code_batch(&writes) } {
      Ok(()) => log::info!("channel scroll: disabled {} reveal routes", writes.len()),
      Err(err) => log::warn!("channel scroll: write batch failed: {err}"),
   }
}

//! Breaks the CDN paths Phoenix builds for avatar decorations and clan
//! badges, and forces the profile card's decoration and effect absent paths.
//!
//! Streamed member bodies can carry the decoration data past the JSON filters,
//! so the image URL alone is not enough. The RVAs are
//! verified against the exact 2498 build by reading the bytes before the
//! patch. String replacements keep the length; branch patches keep the
//! instruction length and jump to the same "cosmetic absent" continuation the
//! client uses when the profile has no cosmetic.

use phoenix_hook::image::Image;

type Patch = (usize, &'static [u8], &'static [u8]);

const AVATAR_PATCHES: &[Patch] = &[
   (
      0x0271_90e3,
      b"/avatar-decoration-presets/",
      b"/avatar-decoration-presenX/",
   ),
   // The chat-host media proxy and media URL builder use the underscore spelling.
   (0x027a_5a10, b"/avatar_decorations/", b"/avatar_decorationsX"),
   (
      0x0748_555a,
      b"avatar-decoration-presets",
      b"avatar-decoration-presenX",
   ),
   // `us-profile-card-decoration`: a null borrowed decoration selects the fallback.
   (0x0c32_6f4b, b"\x74\x35", b"\xEB\x35"),
];

const TAG_PATCHES: &[Patch] = &[
   (0x0273_47e2, b"/clan-badges/", b"/clan-badgeX/"),
   (0x024d_b240, b"guild-tag-badges", b"guild-tag-badgeX"),
   (0x0748_5591, b"clan-badges", b"clan-badgeX"),
];

const BANNER_PATCHES: &[Patch] = &[
   // These builders and the CDN asset-kind table also cover guild banners.
   (0x026e_591e, b"/banners", b"/bannerX"),
   (0x0271_90c7, b"/banners", b"/bannerX"),
   (0x0274_121c, b"/banners", b"/bannerX"),
   (0x0748_55ab, b"banners", b"bannerX"),
];

const EFFECT_PATCHES: &[Patch] = &[
   // The -1 sentinel before the `profile-effect` call initializes an empty
   // child. Leave the following bot app-button and layout logic alone.
   (
      0x0cc4_f077,
      b"\x0F\x84\xB4\x00\x00\x00",
      b"\xE9\xB5\x00\x00\x00\x90",
   ),
];

pub fn install(image: &Image<'static>) {
   let Some(base) = image.segments.iter().map(|segment| segment.addr).min() else {
      return;
   };
   let config = crate::config::get();
   let declutter = &config.declutter;
   let profile = declutter.profile_decorations;
   let enabled = [
      (profile && declutter.avatar_decorations, AVATAR_PATCHES),
      (declutter.hide_server_tags(), TAG_PATCHES),
      (profile, BANNER_PATCHES),
      (profile && declutter.profile_effects, EFFECT_PATCHES),
   ];
   let mut writes: Vec<(usize, &'static [u8])> = Vec::new();
   for &(rva, from, to) in enabled
      .into_iter()
      .filter(|(on, _)| *on)
      .flat_map(|(_, patches)| patches)
   {
      let Some(at) = base.checked_add(rva) else {
         continue;
      };
      if image.read(at, from.len()) != Some(from) {
         log::warn!("cosmetic assets: patch site {rva:#x} moved; left stock");
         continue;
      }
      writes.push((at, to));
   }
   if !writes.is_empty() {
      // One batch means one page-protection pass; a per-site write re-reads
      // /proc/self/maps for every new page in the set.
      // SAFETY: constructor time, before Discord's threads. Every replacement
      // was verified above and keeps its source length and kind.
      match unsafe { image.write_code_batch(&writes) } {
         Ok(()) => log::info!(
            "cosmetic assets: applied {} cosmetic patch(es)",
            writes.len()
         ),
         Err(err) => log::warn!("cosmetic assets: batch: {err}"),
      }
   }
}

//! Hides the DM sidebar promo rows in GPUI itself.
//!
//! `Div::id` receives every element id as a `&str` in RDX/RCX on System V.
//! When the id is one of the promo row ids, the returned Div's
//! `StyleRefinement.display` is set to `Display::None`, so GPUI removes the
//! row from layout instead of leaving an empty painted slot.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
   OnceLock,
   atomic::{
      AtomicUsize,
      Ordering,
   },
};

use phoenix_hook::image::Image;

use crate::{config, font};

type IdFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8, usize) -> *mut u8;
type IdElemFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL_A: OnceLock<IdFn> = OnceLock::new();
static ORIGINAL_B: OnceLock<IdFn> = OnceLock::new();
static ORIGINAL_ELEM: OnceLock<IdElemFn> = OnceLock::new();
static IMAGE: std::sync::atomic::AtomicPtr<Image<'static>> =
   std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);

/// The two `Div::id(&str)` monomorphizations in 2233 share this 20-byte entry.
const PROLOGUE: [u8; 20] = [
   0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xF3, 0x49, 0x89, 0xFE, 0xC6,
   0x44, 0x24, 0x08, 0x02,
];

/// `Div::id(ElementId)` takes the id struct by pointer. Its prologue keeps the
/// same stores but also preserves R12; the shared element offset follows the
/// context accessor, which is unique to this monomorphization.
const ELEM_PROLOGUE: [u8; 20] = [
   0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x49, 0x89, 0xD7, 0x48, 0x89,
   0xF3, 0x49, 0x89, 0xFE,
];
const ELEM_OFFSET: [u8; 7] = [0x49, 0x81, 0xC4, 0x90, 0x03, 0x00, 0x00];

/// Other marketing and upsell surfaces that are siblings of the sidebar
/// rows: premium rows, Orbs, wishlists and full-page offers.
const UPSELL_PREFIXES: &[&[u8]] = &[
   b"dm-nitro",
   b"dm-shop",
   b"dm-quests",
   b"dm-orbs",
   b"dm-wishlist",
   b"dm-premium",
   b"dm-store",
   b"dm-family-center",
   b"nitro",
   b"premium",
   b"promo-",
   b"upsell",
   b"upgrade",
   b"trial-",
   b"bundle-",
   b"gift-promo",
   b"server-tag-upsell",
   b"profile-upsell",
   b"guild-profile-cta",
   b"collectibles-shop",
   b"storefront-",
   b"plan-select",
   b"mkt-nav-",
   b"acct-upsell-",
   b"prof-shop-upsell",
   b"game-shop-",
   b"gdm-nitro-",
   b"banner-get-nitro",
   b"get_nitro",
   b"boost-tab",
   b"quests-tab",
   b"collectibles-tab",
   b"quest-",
   b"wishlist",
   b"pdp-wishlist",
   b"orb-wallet",
   b"collectible-shop",
   b"name-style-nitro",
   b"shop-",
   b"shop_",
];

/// The DM-header and member-row "Not Staff" pills. They are separate from the
/// experiments switch but share the `staffTag` setting.
const STAFF_PREFIXES: &[&[u8]] = &[
   b"dm-header-staff-tag",
   b"member-group-staff-tag",
   b"staff-tag",
   b"non-staff",
   b"not-staff",
];

/// `orbs-` and `quest-home` are separate so the `declutter.orbs` switch can
/// own them without changing the row matcher.
const ORB_PREFIXES: [&[u8]; 1] = [b"orbs-"];

/// Profile decoration, nameplate and banner surfaces. The data filters remove
/// the fields, but streamed user bodies and cached rows can still build these
/// layers, so hide them by id as a fallback.
const DECORATION_PREFIXES: &[&[u8]] = &[
   b"avatar-decoration",
   b"avatar_decoration",
   b"decoration-layer",
   b"profile-decoration",
   b"profile_effect",
   b"profile-effect",
   b"profile_frame",
   b"profile-frame",
   b"nameplate",
   b"profile-banner",
   b"profile_banner",
   b"you-banner",
   b"you_banner",
   b"collectible-effect-layer",
   b"effect-layer",
   b"effect_layer",
   b"member-decoration",
   b"us-profile-card-decoration",
   b"profile-card-decoration",
   b"profile-embed-card-decoration",
   b"identity-decoration",
   b"identity-nameplate",
   b"avatar-decoration-button",
   b"fw-avatar-decoration",
   b"a11y-preview-avatar-decoration",
   b"profile-effects",
   b"profile_effects",
];

fn starts_with_any(id: &[u8], prefixes: &[&[u8]]) -> bool {
   let Some(&first) = id.first() else {
      return false;
   };
   prefixes
      .iter()
      .any(|prefix| prefix.first() == Some(&first) && id.starts_with(prefix))
}

fn is_decoration(id: &[u8]) -> bool {
   starts_with_any(id, DECORATION_PREFIXES)
      || contains_ignore_ascii_case(id, b"decoration")
      || contains_ignore_ascii_case(id, b"nameplate")
      || contains_ignore_ascii_case(id, b"profile-effect")
      || contains_ignore_ascii_case(id, b"profile_effect")
      || contains_ignore_ascii_case(id, b"profile-frame")
      || contains_ignore_ascii_case(id, b"profile_frame")
      || contains_ignore_ascii_case(id, b"profile-banner")
      || contains_ignore_ascii_case(id, b"profile_banner")
      || contains_ignore_ascii_case(id, b"collectible-effect-layer")
      || contains_ignore_ascii_case(id, b"effect-layer")
      || contains_ignore_ascii_case(id, b"effect_layer")
}

pub(crate) fn is_row(id: &[u8]) -> bool {
   starts_with_any(id, UPSELL_PREFIXES) || starts_with_any(id, &ORB_PREFIXES)
}

fn contains_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
   if needle.is_empty() || haystack.len() < needle.len() {
      return false;
   }
   haystack
      .windows(needle.len())
      .any(|window| window.eq_ignore_ascii_case(needle))
}

/// A channel or DM row keeps its own id; the catch-all below must not touch
/// it when its name happens to contain `shop` or `boost`.
fn is_channel_or_user_row(id: &[u8]) -> bool {
   starts_with_any(
      id,
      &[b"channel-", b"dm-", b"member-", b"user-", b"guild-member-"],
   )
}

pub(crate) fn is_boost(id: &[u8]) -> bool {
   starts_with_any(id, &BOOST_PREFIXES)
      || (!is_channel_or_user_row(id) && contains_ignore_ascii_case(id, b"boost"))
}

pub(crate) fn is_shop(id: &[u8]) -> bool {
   starts_with_any(id, &SHOP_PREFIXES)
      || (!is_channel_or_user_row(id) && contains_ignore_ascii_case(id, b"shop"))
}

pub(crate) fn is_staff(id: &[u8]) -> bool {
   starts_with_any(id, STAFF_PREFIXES)
}

/// Server and clan tag surfaces. The tag itself is a `ClanTag` component on
/// profiles, member rows and the profile editor; the settings, coachmarks and
/// adopt flow use the same families. Hiding the element removes its layout
/// slot, not only its paint.
const TAG_PREFIXES: &[&[u8]] = &[
   b"dm-tag",
   b"friend-tag",
   b"gdm-tag",
   b"guild-tag",
   b"guild_tag",
   b"clan-tag",
   b"clan_tag",
   b"server-tag",
   b"server_tag",
   b"profile-guild-tag",
   b"shell-profile-server-tag",
   b"live-clan-tag",
   b"no-server-tag",
   b"wysiwyg-server-tag",
   b"wys-server-tag",
   b"tag-picker-create",
];

pub(crate) fn is_server_tag(id: &[u8]) -> bool {
   starts_with_any(id, TAG_PREFIXES)
}

/// Composer controls that exist only to sell gifts or send a voice message.
/// The prefix is matched on the Div id, so the icon, label and hit target go
/// together.
const COMPOSER_PREFIXES: [&[u8]; 7] = [
   b"composer.gift",
   b"composer-gift",
   b"gift-button",
   b"gift-box",
   b"gift-icon",
   b"voice-message-send",
   b"composer-voice-message",
];

/// Server boost surfaces: the boost tab, the server settings page, the goal
/// menu, applied boost cards and the boost marketing page.
const BOOST_PREFIXES: [&[u8]; 21] = [
   b"guild-powerups",
   b"boost-goal",
   b"applied-boosts",
   // The Guild Boosting component family: applied, unapplied and recommended
   // cards, video cards, the public-servers CTA and the get-Nitro prompt.
   b"gb-",
   b"guild-header-coachmark",
   b"tab-boost",
   b"guild.action:server_boosts",
   b"bm-",
   b"channel-list-boost",
   b"boost-row",
   b"boost-banner",
   b"boost-progress",
   b"guild-boost",
   b"premium-guild-",
   b"channel_list_boost",
   b"boost_goal",
   b"boost_row",
   b"boost_banner",
   b"boost_progress",
   b"guild_boost",
   b"premium_guild",
];

/// Guild Shop surfaces: the tab, page, hero, product rows and checkout.
const SHOP_PREFIXES: [&[u8]; 23] = [
   b"guild-shop",
   b"server-shop",
   b"game-server-shop",
   b"game-shop-",
   b"game_shop-",
   b"tab-shop",
   b"guild.action:server_shop",
   b"guild.action:guild_shop",
   b"shop-",
   b"shop_",
   b"store-",
   b"store_",
   b"storefront-",
   b"storefront_",
   b"collectibles-shop",
   b"collectibles_shop",
   b"channel-list-shop",
   b"channel-list-store",
   b"server_shop",
   b"guild_shop",
   b"game_server_shop",
   b"server_store",
   b"guild_store",
];

pub fn install(image: &Image<'static>) {
   let funcs = crate::locs::find_bytes(image, "scan:divhide-prologue", &PROLOGUE)
      .into_iter()
      .filter(|&func| image.is_function(func))
      .collect::<Vec<_>>();
   if funcs.is_empty() {
      log::warn!("div rows: Div::id prologue not found");
      return;
   }
   let gpui = match crate::locs::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("div rows: {err}");
         return;
      },
   };
   let style = match crate::locs::gpui_style(image, &gpui) {
      Ok(style) => style,
      Err(err) => {
         log::warn!("div rows: {err}");
         return;
      },
   };
   STYLE_MUT.store(gpui.div_style_mut, Ordering::Release);
   DISPLAY.store(style.display, Ordering::Release);
   IMAGE.store(
      std::ptr::from_ref(image).cast_mut(),
      Ordering::Release,
   );
   let prologue = phoenix_hook::pattern::Pattern::new(
      "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08",
   );
   const HOOK_LEN: usize = 20;
   for (index, &func) in funcs.iter().take(2).enumerate() {
      let detour = if index == 0 {
         detour_a as *const () as usize
      } else {
         detour_b as *const () as usize
      };
      let slot = if index == 0 { &ORIGINAL_A } else { &ORIGINAL_B };
      // SAFETY: constructor time, before Discord's threads. Publishing the
      // trampoline before the entry patch removes the wait window.
      let hooked = unsafe {
         image.hook_entry_with(func, prologue, HOOK_LEN, detour, |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, IdFn>(trampoline);
            let _ = slot.set(original);
         })
      };
      match hooked {
         Ok(_) => log::info!("div rows: GPUI row hide hooked @ {func:#x}"),
         Err(err) => log::warn!("div rows: {err}"),
      }
   }
   install_element_id(image);
}

/// The `Div::id(ElementId)` monomorphization takes the id struct by pointer,
/// so the two `&str` hooks never see ids such as the `guild-powerups` card.
/// The prologue hits include unrelated builders; the shared element offset
/// after the context accessor identifies the id variant this build uses.
fn install_element_id(image: &Image<'static>) {
   let hits = crate::locs::find_bytes(image, "scan:divhide-element-id", &ELEM_PROLOGUE);
   let candidates = hits
      .into_iter()
      .filter(|&func| image.is_function(func))
      .filter(|&func| {
         image
            .read(func, 0x80)
            .is_some_and(|code| code.windows(ELEM_OFFSET.len()).any(|w| w == ELEM_OFFSET))
      })
      .collect::<Vec<_>>();
   let [func] = candidates.as_slice() else {
      log::warn!("div rows: Div::id(ElementId) not found");
      return;
   };
   let prologue = phoenix_hook::pattern::Pattern::new(
      "41 57 41 56 41 54 53 48 83 EC 28 49 89 D7 48 89 F3 49 89 FE",
   );
   // SAFETY: constructor time, before Discord's threads. The trampoline is
   // published before the entry patch, and the located function has the
   // checked prologue and element-offset sequence.
   let hooked = unsafe {
      image.hook_entry_with(
         *func,
         prologue,
         ELEM_PROLOGUE.len(),
         detour_elem as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, IdElemFn>(trampoline);
            let _ = ORIGINAL_ELEM.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("div rows: GPUI ElementId hide hooked @ {func:#x}"),
      Err(err) => log::warn!("div rows: ElementId: {err}"),
   }
}


unsafe extern "C" fn detour_a(
   out: *mut u8,
   div: *mut u8,
   id_ptr: *const u8,
   id_len: usize,
) -> *mut u8 {
   // SAFETY: this detour replaced the first `Div::id` entry.
   unsafe { handle(out, div, id_ptr, id_len, *ORIGINAL_A.wait()) }
}

unsafe extern "C" fn detour_b(
   out: *mut u8,
   div: *mut u8,
   id_ptr: *const u8,
   id_len: usize,
) -> *mut u8 {
   // SAFETY: this detour replaced the second `Div::id` entry.
   unsafe { handle(out, div, id_ptr, id_len, *ORIGINAL_B.wait()) }
}

/// `SLEEPY_LOG_UI=1` logs the ids and decisions for emoji, reaction,
/// expression and quick-reaction elements, plus every element a hide rule
/// matches. Digits are replaced, so the log holds component names rather
/// than account or channel ids. `Div::id` does not expose chat text.
pub(crate) fn ui_logging() -> bool {
   use std::sync::OnceLock;
   static ENABLED: OnceLock<bool> = OnceLock::new();
   *ENABLED.get_or_init(|| std::env::var_os("SLEEPY_LOG_UI").is_some())
}

fn ui_interest(id: &[u8]) -> bool {
   const NEEDLES: [&[u8]; 7] = [
      b"emoji",
      b"reaction",
      b"expression",
      b"quick",
      b"frequent",
      b"recommend",
      b"react",
   ];
   NEEDLES
      .iter()
      .any(|needle| contains_ignore_ascii_case(id, needle))
}

fn log_ui(id: &[u8], hidden: bool) {
   use std::{
      collections::HashSet,
      sync::{Mutex, OnceLock, PoisonError},
   };
   if !ui_logging() || (!ui_interest(id) && !hidden) {
      return;
   }
   static SEEN: OnceLock<Mutex<HashSet<Vec<u8>>>> = OnceLock::new();
   let mut seen = SEEN
      .get_or_init(|| Mutex::new(HashSet::new()))
      .lock()
      .unwrap_or_else(PoisonError::into_inner);
   if seen.len() >= 256 {
      return;
   }
   let clean = id
      .iter()
      .take(48)
      .map(|&byte| match byte {
         b'0'..=b'9' => b'#',
         0x20..=0x7e => byte,
         _ => b'?',
      })
      .collect::<Vec<_>>();
   if seen.insert(clean.clone()) {
      log::info!(
         "ui id: {} hidden={hidden}",
         String::from_utf8_lossy(&clean)
      );
   }
}

#[derive(Clone, Copy, Default)]
struct IdFlags {
   row:      bool,
   composer: bool,
   boost:    bool,
   shop:     bool,
   staff:    bool,
   tag:      bool,
   cosmetic: bool,
}

impl IdFlags {
   fn hidden(self) -> bool {
      self.row
         || self.composer
         || self.boost
         || self.shop
         || self.staff
         || self.tag
         || self.cosmetic
   }
}

fn classify(id: &[u8], settings: config::Flags) -> IdFlags {
   let result = IdFlags {
      row:      settings.promo_rows && is_row(id),
      composer: settings.composer_buttons
         && COMPOSER_PREFIXES
            .iter()
            .any(|prefix| id.starts_with(prefix)),
      boost:    settings.server_boost && is_boost(id),
      shop:     settings.server_shop && is_shop(id),
      staff:    settings.staff_tag && is_staff(id),
      tag:      settings.server_tags && is_server_tag(id),
      cosmetic: settings.profile_decorations && is_decoration(id),
   };
   log_ui(id, result.hidden());
   result
}

fn apply_style(ret: *mut u8, flags: IdFlags, system_font: bool) {
   if ret.is_null() || (!flags.hidden() && !system_font) {
      return;
   }
   let style_mut = STYLE_MUT.load(Ordering::Acquire);
   if style_mut == 0 {
      return;
   }
   // SAFETY: `ret` is the Div this call returned, and `style_mut` was read
   // from this build's GPUI locator.
   let style = unsafe { std::mem::transmute::<usize, StyleMutFn>(style_mut)(ret) };
   if style.is_null() {
      return;
   }
   if flags.hidden() {
      // SAFETY: `display` was read from this build's StyleRefinement.
      unsafe { *style.add(DISPLAY.load(Ordering::Acquire)) = 3 };
   }
   if system_font {
      // SAFETY: `style` is the live StyleRefinement this call returned.
      unsafe { font::apply(style) };
   }
}

unsafe fn handle(
   out: *mut u8,
   div: *mut u8,
   id_ptr: *const u8,
   id_len: usize,
   original: IdFn,
) -> *mut u8 {
   // Read the id before calling the original: the argument may be owned
   // storage that the original moves into the returned Div. Keep a panic in
   // our classification or style write from crossing the host's C boundary.
   let (flags, settings) = catch_unwind(AssertUnwindSafe(|| {
      let settings = config::flags();
      if id_ptr.is_null() || id_len == 0 || id_len >= 64 {
         (IdFlags::default(), settings)
      } else {
         // SAFETY: Div::id's id argument is live for the duration of this call.
         let id = unsafe { std::slice::from_raw_parts(id_ptr, id_len) };
         (classify(id, settings), settings)
      }
   }))
   .unwrap_or_default();
   // SAFETY: forwards Div::id's own arguments.
   let ret = unsafe { original(out, div, id_ptr, id_len) };
   let _ = catch_unwind(AssertUnwindSafe(|| {
      apply_style(ret, flags, settings.system_font);
   }));
   ret
}

/// The SmolStr tag every static `ElementId` name uses. Inline and heap names
/// are rejected because only a static name points into the image's rodata.
const STATIC_STR_TAG: u8 = 0x18;

/// Reads a static `ElementId` name. `ElementId` is a 0x28-byte enum: the
/// discriminant is the first byte, `Name` (2) carries a SmolStr at `+8`, and
/// `NamedInteger` (5) carries a u64 at `+8` and the SmolStr at `+0x10`. The
/// SmolStr is a tag byte, then a pointer and length on the next 16 bytes.
///
/// # Safety
///
/// `id` points to a live 0x28-byte `ElementId` for the duration of the call.
unsafe fn element_name<'a>(id: *const u8, image: &'a Image<'_>) -> Option<&'a [u8]> {
   // SAFETY: the caller guarantees a live 0x28-byte struct.
   let (tag_at, ptr_at, len_at) = match unsafe { *id } {
      2 => (8, 0x10, 0x18),
      5 => (0x10, 0x18, 0x20),
      _ => return None,
   };
   // SAFETY: the tag byte is inside the same live struct.
   if unsafe { *id.add(tag_at) } != STATIC_STR_TAG {
      return None;
   }
   // SAFETY: the pointer word is inside the same live struct.
   let ptr = unsafe { std::ptr::read_unaligned(id.add(ptr_at).cast::<usize>()) };
   // SAFETY: the length word is inside the same live struct.
   let len = unsafe { std::ptr::read_unaligned(id.add(len_at).cast::<usize>()) };
   let end = ptr.checked_add(len)?;
   if ptr == 0 || len == 0 || len >= 64 {
      return None;
   }
   // Only read immutable, non-executable image bytes. This rejects .data,
   // .bss and .got, which other threads can write.
   let segment = image.segments.iter().find(|segment| {
      !segment.writable
         && !segment.executable
         && ptr >= segment.addr
         && segment
            .addr
            .checked_add(segment.bytes.len())
            .is_some_and(|base_end| end <= base_end)
   })?;
   segment.bytes.get(ptr - segment.addr..end - segment.addr)
}

unsafe extern "C" fn detour_elem(out: *mut u8, div: *mut u8, id: *const u8) -> *mut u8 {
   let (flags, named, settings) = catch_unwind(AssertUnwindSafe(|| {
      let image = IMAGE.load(Ordering::Acquire);
      let settings = config::flags();
      if id.is_null() || image.is_null() {
         (IdFlags::default(), false, settings)
      } else {
         // SAFETY: Div::id(ElementId) passes a live id struct, and `image` is
         // the descriptor stored at install.
         let name = unsafe { element_name(id, &*image) };
         name.map_or_else(
            || (IdFlags::default(), false, settings),
            |name| (classify(name, settings), true, settings),
         )
      }
   }))
   .unwrap_or_else(|_| (IdFlags::default(), false, config::Flags::default()));
   let original = *ORIGINAL_ELEM.wait();
   // SAFETY: forwards Div::id(ElementId)'s own arguments.
   let ret = unsafe { original(out, div, id) };
   // A non-name variant has no readable id, so leave its style alone rather
   // than writing the font onto an emoji or reaction element.
   if named {
      let _ = catch_unwind(AssertUnwindSafe(|| {
         apply_style(ret, flags, settings.system_font);
      }));
   }
   ret
}

#[cfg(test)]
mod tests {
   use super::{
      Image, element_name, is_boost, is_decoration, is_row, is_server_tag, is_shop, is_staff,
   };

   #[test]
   fn hides_decoration_and_banner_layers() {
      for id in [
         &b"avatar-decoration-1"[..],
         &b"profile-effect-2"[..],
         &b"profile_frame"[..],
         &b"nameplate"[..],
         &b"decoration-layer"[..],
         &b"profile-banner"[..],
         &b"collectible-effect-layer"[..],
         &b"effect-layer"[..],
         &b"member-decoration"[..],
         &b"us-profile-card-decoration"[..],
         &b"profile-embed-card-decoration"[..],
         &b"identity-nameplate-tile"[..],
         &b"identity-decoration"[..],
      ] {
         assert!(is_decoration(id), "{:?} was kept", String::from_utf8_lossy(id));
      }
      for id in [
         &b"channel-1"[..],
         &b"dm-friends"[..],
         &b"settings-row"[..],
      ] {
         assert!(!is_decoration(id), "{:?} was hidden", String::from_utf8_lossy(id));
      }
   }

   #[test]
   fn classifies_marketing_rows_and_leaves_navigation_alone() {
      for id in [
         &b"dm-nitro-row"[..],
         &b"dm-quests"[..],
         &b"dm-orbs"[..],
         &b"nitro-home"[..],
         &b"premium-tab"[..],
         &b"promo-banner"[..],
         &b"upsell-banner"[..],
         &b"trial-card"[..],
         &b"gift-promo-button-box"[..],
         &b"profile-upsell"[..],
         &b"guild-profile-cta"[..],
         &b"storefront-gift-modal"[..],
         &b"plan-select"[..],
         &b"orbs-balance"[..],
         &b"quest-home"[..],
         &b"mkt-nav-wishlist"[..],
         &b"nitro-tab"[..],
         &b"shop-tab"[..],
         &b"game-shop-card-1"[..],
         &b"gdm-nitro-banner"[..],
         &b"upgrade-banner"[..],
         &b"premiumtier-card"[..],
         &b"nitro"[..],
      ] {
         assert!(is_row(id), "{:?} was kept", String::from_utf8_lossy(id));
      }
      for id in [
         &b"dm-friends"[..],
         &b"channel-1"[..],
         &b"settings-row"[..],
         &b"composer"[..],
      ] {
         assert!(!is_row(id), "{:?} was hidden", String::from_utf8_lossy(id));
      }
   }


   #[test]
   fn classifies_server_tag_surfaces() {
      for id in [
         &b"dm-tag"[..],
         &b"friend-tag"[..],
         &b"gdm-tags"[..],
         &b"profile-guild-tag"[..],
         &b"shell-profile-server-tag"[..],
         &b"guild-tag-badges"[..],
         &b"guild_tag_panel"[..],
         &b"clan-tag"[..],
         &b"clan_tag"[..],
         &b"server-tag-upsell"[..],
         &b"no-server-tag"[..],
         &b"wysiwyg-server-tag-focus"[..],
         &b"tag-picker-create"[..],
      ] {
         assert!(is_server_tag(id), "{:?} was kept", String::from_utf8_lossy(id));
      }
      for id in [
         &b"channel-1"[..],
         &b"dm-friends"[..],
         &b"forum-tag-filter"[..],
         &b"game-tags"[..],
         &b"settings-row"[..],
      ] {
         assert!(
            !is_server_tag(id),
            "{:?} was hidden",
            String::from_utf8_lossy(id)
         );
      }
   }

   #[test]
   fn classifies_boost_and_shop_families() {
      assert!(is_boost(b"guild-powerups-row"));
      assert!(is_boost(b"guild-boosting-marketing"));
      assert!(is_boost(b"tab-boost"));
      assert!(is_boost(b"channel-list-boost-goal"));
      assert!(is_boost(b"boost-goal"));
      assert!(is_boost(b"Boosts"));
      assert!(is_boost(b"gb-recommended-card"));
      assert!(is_boost(b"gb-video-card"));
      assert!(is_boost(b"guild-header-coachmark"));
      assert!(is_shop(b"guild-shop-tab"));
      assert!(is_shop(b"Shop"));
      assert!(is_shop(b"store-row"));
      assert!(is_shop(b"server-shop"));
      assert!(is_shop(b"game-server-shop-card"));
      // The channel-list action row next to Browse Channels.
      assert!(is_shop(b"game-shop-row"));
      assert!(is_shop(b"game-shop-row-shine"));
      assert!(is_staff(b"dm-header-staff-tag"));
      assert!(!is_staff(b"dm-header-name"));
      assert!(!is_boost(b"dm-boostly"));
      assert!(!is_shop(b"dm-shopping"));
   }

   #[test]
   fn decodes_static_element_ids() {
      use phoenix_hook::image::{Segment, SegmentBytes};
      let name = Box::leak(b"boost-goal".to_vec().into_boxed_slice());
      let mut image = Image {
         path: String::new(),
         build_id: None,
         segments: vec![Segment {
            addr: name.as_ptr() as usize,
            bytes: SegmentBytes::from(&*name),
            executable: false,
            writable: false,
         }],
         eh_frame_hdr: None,
         arm_exidx: None,
         pdata: None,
         pointer_width: std::mem::size_of::<usize>(),
      };
      let ptr = name.as_ptr() as usize;
      let len = name.len();
      let mut id = [0u8; 0x28];
      id[0] = 2;
      id[8] = 0x18;
      id[0x10..0x18].copy_from_slice(&ptr.to_ne_bytes());
      id[0x18..0x20].copy_from_slice(&len.to_ne_bytes());
      // SAFETY: the test builds a live 0x28-byte ElementId and the segment
      // borrows the leaked name for the test's life.
      let got = unsafe { element_name(id.as_ptr(), &image) }.unwrap();
      assert_eq!(got, &b"boost-goal"[..]);

      id[0] = 5;
      id[8..0x10].copy_from_slice(&7u64.to_ne_bytes());
      id[0x10] = 0x18;
      id[0x18..0x20].copy_from_slice(&ptr.to_ne_bytes());
      id[0x20..0x28].copy_from_slice(&len.to_ne_bytes());
      // SAFETY: the same live struct holds the NamedInteger name at +0x10.
      assert_eq!(
         // SAFETY: the test builds a live 0x28-byte ElementId.
         unsafe { element_name(id.as_ptr(), &image) }.unwrap(),
         &b"boost-goal"[..]
      );

      image.segments[0].writable = true;
      // SAFETY: only the segment's writable flag changed; the struct is live.
      assert!(unsafe { element_name(id.as_ptr(), &image) }.is_none());
   }
}

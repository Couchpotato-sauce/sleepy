//! Hides the DM sidebar promo rows in GPUI itself.
//!
//! `Div::id` receives every element id as a `&str` in RDX/RCX on System V.
//! When the id is one of the promo row ids, the returned Div's
//! `StyleRefinement.display` is set to `Display::None`, so GPUI removes the
//! row from layout instead of leaving an empty painted slot.

use std::{
   collections::HashSet,
   sync::{
      Mutex,
      OnceLock,
      PoisonError,
      atomic::{AtomicUsize, Ordering},
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::desktop;

use crate::{config, font};

type IdFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8, usize) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL_A: OnceLock<IdFn> = OnceLock::new();
static LOG_IDS: OnceLock<bool> = OnceLock::new();
static ORIGINAL_B: OnceLock<IdFn> = OnceLock::new();
static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);

/// The two `Div::id` monomorphizations in 2233 share this 20-byte entry.
const PROLOGUE: [u8; 20] = [
   0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xF3, 0x49, 0x89, 0xFE, 0xC6,
   0x44, 0x24, 0x08, 0x02,
];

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
   b"nitro-upsell",
   b"nitro-home",
   b"premium-",
   b"premium_",
   b"promo-",
   b"upsell-",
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
   b"nitro-",
   b"nitro_",
   b"nitro-tab",
   b"boost-tab",
   b"shop-tab",
   b"quests-tab",
   b"quest-home-tab",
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

/// `orbs-` and `quest-home` are separate so a future `orbs` switch can own
/// them without changing the row matcher.
const ORB_PREFIXES: [&[u8]; 2] = [b"orbs-", b"quest-home"];

fn starts_with_any(id: &[u8], prefixes: &[&[u8]]) -> bool {
   prefixes.iter().any(|prefix| id.starts_with(prefix))
}

fn is_row(id: &[u8]) -> bool {
   starts_with_any(id, UPSELL_PREFIXES) || starts_with_any(id, &ORB_PREFIXES)
}

fn is_boost(id: &[u8]) -> bool {
   starts_with_any(id, &BOOST_PREFIXES)
}

fn is_shop(id: &[u8]) -> bool {
   starts_with_any(id, &SHOP_PREFIXES)
}

fn is_staff(id: &[u8]) -> bool {
   starts_with_any(id, STAFF_PREFIXES)
}

/// Composer controls that exist only to sell gifts or send a voice message.
/// The prefix is matched on the Div id, so the icon, label and hit target go
/// together.
const COMPOSER_PREFIXES: [&[u8]; 5] = [
   b"gift-button",
   b"gift-box",
   b"gift-icon",
   b"voice-message-send",
   b"composer-voice-message",
];

/// Server boost surfaces: the boost tab, the server settings page, the goal
/// menu, applied boost cards and the boost marketing page.
const BOOST_PREFIXES: [&[u8]; 9] = [
   b"guild-powerups",
   b"guild-boosting",
   b"boost-goal-menu",
   b"applied-boosts",
   b"gb-applied-",
   b"tab-boost",
   b"premium_guild_subscriptions_sidebar_item",
   b"guild.action:server_boosts",
   b"bm-",
];

/// Guild Shop surfaces: the tab, page, hero, product rows and checkout.
const SHOP_PREFIXES: [&[u8]; 6] = [
   b"guild-shop",
   b"server-shop",
   b"game-server-shop",
   b"tab-shop",
   b"guild.action:server_shop",
   b"guild.action:guild_shop",
];

pub fn install(image: &Image<'static>) {
   let funcs = image.find_bytes(&PROLOGUE);
   if funcs.is_empty() {
      log::warn!("div rows: Div::id prologue not found");
      return;
   }
   let gpui = match desktop::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("div rows: {err}");
         return;
      },
   };
   let style = match desktop::gpui_style(image, &gpui) {
      Ok(style) => style,
      Err(err) => {
         log::warn!("div rows: {err}");
         return;
      },
   };
   STYLE_MUT.store(gpui.div_style_mut, Ordering::Release);
   DISPLAY.store(style.display, Ordering::Release);
   let prologue = phoenix_hook::pattern::Pattern::new(
      "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08",
   );
   const HOOK_LEN: usize = 20;
   for (index, &func) in funcs.iter().take(2).enumerate() {
      crate::mark_patched_range(func, HOOK_LEN);
      let detour = if index == 0 {
         detour_a as *const () as usize
      } else {
         detour_b as *const () as usize
      };
      // SAFETY: constructor time, before Discord's threads.
      let trampoline = match unsafe { image.hook_entry(func, prologue, HOOK_LEN, detour) } {
         Ok(trampoline) => trampoline,
         Err(err) => {
            log::warn!("div rows: {err}");
            continue;
         },
      };
      // SAFETY: the trampoline replays the displaced prologue.
      let original = unsafe { std::mem::transmute::<usize, IdFn>(trampoline) };
      let slot = if index == 0 { &ORIGINAL_A } else { &ORIGINAL_B };
      let _ = slot.set(original);
      log::info!("div rows: GPUI row hide hooked @ {func:#x}");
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

unsafe fn handle(
   out: *mut u8,
   div: *mut u8,
   id_ptr: *const u8,
   id_len: usize,
   original: IdFn,
) -> *mut u8 {
   // Read the id before calling the original: the argument may be an owned
   // ElementId whose storage the original moves into the returned Div.
   let flags = config::flags();
   let (is_row, is_composer, is_boost, is_shop, is_staff) =
      if id_ptr.is_null() || id_len == 0 || id_len >= 64 {
         (false, false, false, false, false)
      } else {
      // SAFETY: Div::id's id argument is live for the duration of this call.
      let id = unsafe { std::slice::from_raw_parts(id_ptr, id_len) };
      let is_row = flags.promo_rows && is_row(id);
      let is_composer = flags.composer_buttons
         && COMPOSER_PREFIXES
            .iter()
            .any(|prefix| id.starts_with(prefix));
      let is_boost = flags.server_boost && is_boost(id);
      let is_shop = flags.server_shop && is_shop(id);
      let is_staff = flags.staff_tag && is_staff(id);
      if *LOG_IDS.get_or_init(|| std::env::var_os("SLEEPY_LOG_DIV_IDS").is_some()) {
         static LOGGED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
         let text = String::from_utf8_lossy(id).into_owned();
         let mut seen = LOGGED
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
         if seen.insert(text.clone()) {
            log::info!("div id: {}", text.escape_debug());
         }
      }
      (is_row, is_composer, is_boost, is_shop, is_staff)
   };
   // SAFETY: forwards Div::id's own arguments.
   let ret = unsafe { original(out, div, id_ptr, id_len) };
   let hide = is_row || is_composer || is_boost || is_shop || is_staff;
   if (hide || flags.system_font) && !ret.is_null() {
      let style_mut = STYLE_MUT.load(Ordering::Acquire);
      if style_mut != 0 {
         // SAFETY: the Div was just copied to `ret`.
         let style = unsafe { std::mem::transmute::<usize, StyleMutFn>(style_mut)(ret) };
         if !style.is_null() {
            if hide {
               // SAFETY: `display` was read from this build's StyleRefinement.
               unsafe { *style.add(DISPLAY.load(Ordering::Acquire)) = 3 };
            }
            if flags.system_font {
               // SAFETY: `style` is the live StyleRefinement this call returned.
               unsafe { font::apply(style, true) };
            }
         }
      }
   }
   ret
}

#[cfg(test)]
mod tests {
   use super::{is_boost, is_row, is_shop, is_staff};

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
   fn classifies_boost_and_shop_families() {
      assert!(is_boost(b"guild-powerups-row"));
      assert!(is_boost(b"guild-boosting-marketing"));
      assert!(is_boost(b"tab-boost"));
      assert!(is_shop(b"guild-shop-tab"));
      assert!(is_shop(b"server-shop"));
      assert!(is_shop(b"game-server-shop-card"));
      assert!(is_staff(b"dm-header-staff-tag"));
      assert!(!is_staff(b"dm-header-name"));
      assert!(!is_boost(b"dm-boostly"));
      assert!(!is_shop(b"dm-shopping"));
   }
}

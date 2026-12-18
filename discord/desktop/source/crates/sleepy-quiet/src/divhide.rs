//! Hides the DM sidebar promo rows in GPUI itself.
//!
//! `Div::id` receives every element id as a `&str` in RDX/RCX on System V.
//! When the id is one of the promo row ids, the returned Div's
//! `StyleRefinement.display` is set to `Display::None`, so GPUI removes the
//! row from layout instead of leaving an empty painted slot.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
   OnceLock,
   atomic::{AtomicUsize, Ordering},
};

use phoenix_hook::image::Image;

use crate::{
   config, contains_ignore_ascii_case,
   patterns::{Patterns, patterns},
};

type IdFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8, usize) -> *mut u8;
type IdElemFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8) -> *mut u8;
type IdNamedFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8) -> *mut u8;
type IdMessageFn = unsafe extern "C" fn(*mut u8, *const u8, usize, *mut u8) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL_A: OnceLock<IdFn> = OnceLock::new();
static ORIGINAL_B: OnceLock<IdFn> = OnceLock::new();
static ORIGINAL_ELEM: [OnceLock<IdElemFn>; 2] = [const { OnceLock::new() }; 2];
static ORIGINAL_NAMED: [OnceLock<IdNamedFn>; 3] = [const { OnceLock::new() }; 3];
static ORIGINAL_MESSAGE_BADGE: OnceLock<IdMessageFn> = OnceLock::new();
static IMAGE: std::sync::atomic::AtomicPtr<Image<'static>> =
   std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);

/// The two `Div::id(&str)` monomorphizations share this 20-byte entry.
const PROLOGUE: [u8; 20] = [
   0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xF3, 0x49, 0x89, 0xFE, 0xC6,
   0x44, 0x24, 0x08, 0x02,
];

/// `Div::id((&str, u64))`: the NamedInteger variant some tag pills use. It
/// stores the id into the element directly, so neither `&str` nor the
/// pointer `ElementId` entries see it.
const NAMED_PREFIX: [u8; 27] = [
   0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xF3, 0x49, 0x89, 0xFE, 0x0F,
   0x10, 0x02, 0x48, 0x8B, 0x42, 0x10, 0xC6, 0x44, 0x24, 0x08, 0x05,
];
/// `Div::id(ElementId)` takes the id struct by pointer. Its prologue keeps the
/// same stores but also preserves R12; the shared element offset follows the
/// context accessor, which is unique to this monomorphization.
const ELEM_PROLOGUE: [u8; 20] = [
   0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x49, 0x89, 0xD7, 0x48, 0x89,
   0xF3, 0x49, 0x89, 0xFE,
];
const ELEM_OFFSET: [u8; 7] = [0x49, 0x81, 0xC4, 0xC8, 0x03, 0x00, 0x00];

/// Other marketing and upsell surfaces that are siblings of the sidebar
/// rows: premium rows, Orbs, wishlists and full-page offers.
const UPSELL_PREFIXES: &Patterns = patterns!(
   "dm-nitro",
   "dm-shop",
   "dm-quests",
   "dm-orbs",
   "dm-wishlist",
   "dm-premium",
   "dm-store",
   "dm-family-center",
   "nitro",
   "premium",
   "promos-",
   "promos_",
   "upgrade",
   "trial-",
   "bundle-",
   "gift-reminder",
   "wys-trial",
   "billing-settings-banner",
   "checkout-trial",
   "family-center-banner",
   "profile-checkpoint-",
   "checkpoint-",
   "acct-checkpoint",
   "account-checkpoint",
   "checkpoint_2026",
   "settings-nitro",
   "settings-shop",
   "settings-gift",
   "settings-subscription",
   "settings-premium",
   "settings-family",
   "guild-profile-cta",
   "collectibles-shop",
   "storefront-",
   "plan-select",
   "mkt-nav-",
   "game-shop-",
   "gdm-nitro-",
   "banner-get-nitro",
   "get_nitro",
   "boost-tab",
   "quests-tab",
   "collectibles-tab",
   "quest-",
   "wishlist",
   "pdp-wishlist",
   "collectible-shop",
   "name-style-nitro",
   "shop-",
   "shop_",
);

/// The DM-header and member-row "Not Staff" pills. They are separate from the
/// experiments switch but share the `staffTag` setting.
const STAFF_PREFIXES: &Patterns = patterns!(
   "dm-header-staff-tag",
   "member-group-staff-tag",
   "staff-tag",
   "non-staff",
   "not-staff",
);

/// Orb surfaces outside the DM row: balances, wallet claims, the Orb Void
/// stage and its terms, volume and tally views, and the game-shop balance
/// cards. `declutter.orbs` owns these; `promoRows` also hides them because
/// `is_row` shares the list.
const ORB_PREFIXES: &Patterns = patterns!(
   "orb-",
   "orb_",
   "orbs-",
   "orbs_",
   "balance-orb",
   "balance_orb",
   "xgp-orb",
   "nitro-orb",
   "pdp-orb",
   "account-orb",
   "acct-orb",
   "profile-orb",
   "virtual-currency",
   "virtual_currency",
);

/// Profile decoration, nameplate and banner surfaces. The data filters remove
/// the fields, but streamed user bodies and cached rows can still build these
/// layers, so hide them by id as a fallback.
const DECORATION_PREFIXES: &Patterns = patterns!(
   "you-banner",
   "you_banner",
   "profile-badge",
   "profile_badge",
   "profile-card-badge",
   "profile-card_badge",
   "profile-card-banner",
   "profile-card-effect",
   "profile-card-frame",
   "profile-embed-frame",
   "identity-embed-badge",
   "identity-badge",
   "profile-embed-badge",
   "profile_embed_badge",
   "username-badges",
   "acct-badge",
   "account-badge",
   "account-popout-edit-profile-new-badge",
   "badge-staff",
   "acct-edit",
   "account-edit",
);

/// Profile popout section dividers and spacers. Hide only the id-bearing
/// wrapper; the child `divider-hold`/`{}-{}` nodes caused a blank screen when
/// hidden in an earlier build.
fn is_profile_divider(id: &[u8]) -> bool {
   const SURFACES: &Patterns = patterns!(
      "profile",
      "hosted",
      "user-popout",
      "account-popout",
      "user-context"
   );
   (contains_ignore_ascii_case(id, b"divider") || contains_ignore_ascii_case(id, b"separator"))
      && (id.starts_with(b"acct-") || SURFACES.occurs_ignore_ascii_case(id))
}

/// The checkpoint surfaces use both `checkpoint-*` ids and CamelCase hosted
/// component names such as `CheckpointProfileEntrypoint`. Match those
/// compounds without hiding unrelated text like `checkpointed`.
fn is_checkpoint_id(id: &[u8]) -> bool {
   const NEEDLES: &Patterns = patterns!(
      "checkpointprofile",
      "checkpoint-profile",
      "checkpointcard",
      "checkpoint-card",
      "checkpointuser",
      "checkpoint-user",
      "checkpoint2026",
      "acctcheckpoint",
   );
   NEEDLES.occurs_ignore_ascii_case(id)
}

fn is_decoration(id: &[u8]) -> bool {
   const LAYERS: &Patterns = patterns!(
      "decoration",
      "nameplate",
      "profile-effect",
      "profile_effect",
      "profile-frame",
      "profile_frame",
      "profile-banner",
      "profile_banner",
      "effect-layer",
      "effect_layer",
   );
   DECORATION_PREFIXES.matches_prefix(id) || LAYERS.occurs_ignore_ascii_case(id)
}

fn is_row(id: &[u8]) -> bool {
   UPSELL_PREFIXES.matches_prefix(id) || is_orb(id) || is_checkpoint_id(id) || is_promo_popup(id)
}

/// Promo and upsell surfaces whose ids put the family word mid-name or use
/// CamelCase hosted component names, plus the coachmarks, nagbars, popovers
/// and reminder banners that sell them. Channel, DM, member and user rows are
/// left alone so a real row that happens to contain one of those words stays.
fn contains_id_word(id: &[u8], word: &[u8]) -> bool {
   id.windows(word.len()).enumerate().any(|(at, window)| {
      window.eq_ignore_ascii_case(word)
         && (at == 0 || !id[at - 1].is_ascii_alphanumeric())
         && (at + word.len() == id.len() || !id[at + word.len()].is_ascii_alphanumeric())
   })
}

fn is_promo_popup(id: &[u8]) -> bool {
   if is_channel_or_user_row(id) {
      return false;
   }
   const PROMOS: &Patterns = patterns!(
      "upsell",
      "promotion",
      "coachmark",
      "marketing",
      "promo-",
      "-promo",
      "_promo",
      "promo_",
      "offer",
   );
   const FAMILIES: &Patterns = patterns!(
      "gift",
      "nitro",
      "premium",
      "shop",
      "boost",
      "quest",
      "orb",
      "checkpoint",
      "reward",
      "family",
      "store",
      "discount",
      "subscription",
   );
   const SURFACES: &Patterns = patterns!(
      "promo",
      "trial",
      "popup",
      "popover",
      "nagbar",
      "modal",
      "banner",
      "toast",
      "interstitial",
      "reminder",
   );
   PROMOS.occurs_ignore_ascii_case(id)
      || contains_id_word(id, b"trial")
      || (FAMILIES.occurs_ignore_ascii_case(id) && SURFACES.occurs_ignore_ascii_case(id))
}

fn is_orb(id: &[u8]) -> bool {
   ORB_PREFIXES.matches_prefix(id)
}

/// A channel or DM row keeps its own id; the catch-all below must not touch
/// it when its name happens to contain `shop` or `boost`.
fn is_channel_or_user_row(id: &[u8]) -> bool {
   const ROWS: &Patterns = patterns!("channel-", "dm-", "member-", "user-", "guild-member-");
   ROWS.matches_prefix(id)
}

fn is_boost(id: &[u8]) -> bool {
   BOOST_PREFIXES.matches_prefix(id)
      || (!is_channel_or_user_row(id) && contains_ignore_ascii_case(id, b"boost"))
}

fn is_shop(id: &[u8]) -> bool {
   SHOP_PREFIXES.matches_prefix(id)
      || (!is_channel_or_user_row(id) && contains_ignore_ascii_case(id, b"shop"))
}

fn is_staff(id: &[u8]) -> bool {
   STAFF_PREFIXES.matches_prefix(id)
}

/// Server and clan tag surfaces. The tag itself is a `ClanTag` component on
/// profiles, member rows and the profile editor; the settings, coachmarks and
/// adopt flow use the same families. Hiding the element removes its layout
/// slot, not only its paint.
const TAG_PREFIXES: &Patterns = patterns!(
   "tag-pill",
   "pinned-first-message-tag",
   "fw-voice-user-tag",
   "reply-badge",
   "reply-tag",
   "tag-bullet",
   "profile-card-tag",
   "profile-official-tag",
   "profile-app-tag",
   "command-tag",
   "command-target-tag",
   "thread-tag",
   "gp-preview-tag",
   "guild-badge",
   "gp-guild-badge",
   "guild-header-badge",
   "guild-header-popout-guild-tag",
   "clan-badge",
   "dm-tag",
   "friend-tag",
   "gdm-tag",
   "guild-tag",
   "guild_tag",
   "clan-tag",
   "clan_tag",
   "server-tag",
   "server_tag",
   "profile-guild-tag",
   "shell-profile-server-tag",
   "live-clan-tag",
   "no-server-tag",
   "wysiwyg-server-tag",
   "wys-server-tag",
   "tag-picker-create",
);

fn is_server_tag(id: &[u8]) -> bool {
   TAG_PREFIXES.matches_prefix(id)
}

/// Composer controls that exist only to sell gifts or send a voice message.
/// The prefix is matched on the Div id, so the icon, label and hit target go
/// together.
const COMPOSER_PREFIXES: &Patterns = patterns!(
   "composer.gift",
   "composer-gift",
   "gift-button",
   "gift-box",
   "gift-icon",
   "voice-message-send",
   "composer-voice-message",
   "Record Voice Message",
);

/// Prefixes that the general `boost` match misses, including the exception
/// inside protected channel rows.
const BOOST_PREFIXES: &Patterns = patterns!(
   "bp-",
   "guild-powerups",
   // The Guild Boosting component family: applied, unapplied and recommended
   // cards, video cards, the public-servers CTA and the get-Nitro prompt.
   "gb-",
   "guild-header-coachmark",
   "bm-",
   "channel-list-boost",
   "guild-header-popout-premium-subscribe",
   "premium-guild-",
   "guild.action:premium_progress_bar",
   "guild-premium-progress-bar",
   "premium_guild",
);

/// Store aliases and exceptions inside protected channel rows. Other shop
/// surfaces already match the general `shop` check.
const SHOP_PREFIXES: &Patterns = patterns!(
   "store-",
   "store_",
   "storefront-",
   "storefront_",
   "channel-list-shop",
   "channel-list-store",
   "server_store",
   "guild_store",
);

pub fn install(image: &Image<'static>) {
   let funcs = crate::locs::find_bytes(image, "scan:divhide-prologue", &PROLOGUE)
      .into_iter()
      .filter(|&func| image.is_function(func))
      .collect::<Vec<_>>();
   if funcs.is_empty() {
      log::warn!("div rows: Div::id prologue not found");
      return;
   }
   if funcs.len() > 2 {
      log::warn!(
         "div rows: {} Div::id prologue hits, expected one or two; leaving them stock",
         funcs.len()
      );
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
   IMAGE.store(std::ptr::from_ref(image).cast_mut(), Ordering::Release);
   let prologue = phoenix_hook::pattern::Pattern::new(
      "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08",
   );
   const HOOK_LEN: usize = 20;
   for (index, &func) in funcs.iter().enumerate() {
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
   install_named_integer(image);
   install_message_badge(image);
   install_profile_divider_patch(image);
}

/// The profile section divider is a Mana component: it hashes its
/// `divider-hold` id, so the GPUI id hooks never see it. Its callers treat the
/// `2` return tag as "no element" and skip adding the divider. Take that exit
/// after the component has initialised its context, before it builds the
/// element. Only this build's profile view calls the component.
fn install_profile_divider_patch(image: &Image<'static>) {
   const START: usize = 0x0bce_7d11;
   const SITE: usize = 0x0bce_7dbb;
   const EXIT: usize = 0x0bce_7ee8;
   const START_BYTES: [u8; 16] = [
      0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xEC, 0xC0, 0x00, 0x00,
      0x00,
   ];
   const SITE_BYTES: [u8; 7] = [0x49, 0x81, 0xC5, 0xD8, 0x07, 0x00, 0x00];
   const EXIT_BYTES: [u8; 4] = [0xC6, 0x43, 0x10, 0x02];
   if !phoenix_sigs::desktop::is_target(image) || !config::flags().profile_dividers {
      return;
   }
   let Some(base) = image.segments.first().map(|segment| segment.addr) else {
      return;
   };
   let start = base + START;
   let site = base + SITE;
   let exit = base + EXIT;
   if image.read(start, START_BYTES.len()) != Some(&START_BYTES)
      || image.read(site, SITE_BYTES.len()) != Some(&SITE_BYTES)
      || image.read(exit, EXIT_BYTES.len()) != Some(&EXIT_BYTES)
   {
      log::warn!("div rows: profile divider component changed; leaving it stock");
      return;
   }
   let (Ok(exit_i), Ok(next_i)) = (i64::try_from(exit), i64::try_from(site + 5)) else {
      return;
   };
   let Ok(rel) = i32::try_from(exit_i - next_i) else {
      return;
   };
   let patch = divider_jump(rel);
   // SAFETY: the exact desktop divider component and its "no element" exit were
   // checked above; the five-byte jump replaces a complete instruction.
   match unsafe { image.write_code(site, &patch) } {
      Ok(()) => log::info!("div rows: profile dividers return empty"),
      Err(err) => log::warn!("div rows: profile divider patch failed: {err}"),
   }
}

fn divider_jump(rel: i32) -> [u8; 5] {
   let mut patch = [0u8; 5];
   patch[0] = 0xE9;
   patch[1..].copy_from_slice(&rel.to_le_bytes());
   patch
}

/// The `Div::id(ElementId)` monomorphizations take the id struct by pointer,
/// so the two `&str` hooks never see ids such as the `guild-powerups` card.
/// The prologue hits include unrelated builders; the shared element offset
/// after the context accessor identifies the id variants this build uses.
/// The build has two: the plain div id and the stateful/child variant.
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
   if candidates.is_empty() || candidates.len() > 2 {
      log::warn!(
         "div rows: Div::id(ElementId) found {} candidates, expected 1 or 2",
         candidates.len()
      );
      return;
   }
   let detours = [
      detour_elem_a as *const () as usize,
      detour_elem_b as *const () as usize,
   ];
   for (index, &func) in candidates.iter().enumerate() {
      let prologue = phoenix_hook::pattern::Pattern::new(
         "41 57 41 56 41 54 53 48 83 EC 28 49 89 D7 48 89 F3 49 89 FE",
      );
      // SAFETY: constructor time, before Discord's threads. The trampoline is
      // published before the entry patch, and the located function has the
      // checked prologue and element-offset sequence.
      let hooked = unsafe {
         image.hook_entry_with(
            func,
            prologue,
            ELEM_PROLOGUE.len(),
            detours[index],
            |trampoline| {
               // SAFETY: the trampoline replays the displaced prologue.
               let original = std::mem::transmute::<usize, IdElemFn>(trampoline);
               let _ = ORIGINAL_ELEM[index].set(original);
            },
         )
      };
      match hooked {
         Ok(_) => log::info!("div rows: GPUI ElementId hide hooked @ {func:#x}"),
         Err(err) => log::warn!("div rows: ElementId @ {func:#x}: {err}"),
      }
   }
}

/// The `Div::id((&str, u64))` variant appears as one to three identical
/// monomorphizations on the supported build; each has the `+0x3c8` sentinel
/// check and the same tuple ABI.
fn install_named_integer(image: &Image<'static>) {
   let hits = crate::locs::find_bytes(image, "scan:divhide-named-integer", &NAMED_PREFIX);
   let candidates = hits
      .into_iter()
      .filter(|&func| image.is_function(func))
      .filter(|&func| {
         image.read(func, 0x80).is_some_and(|code| {
            code
               .windows(8)
               .any(|w| w == [0x80, 0xb8, 0xc8, 0x03, 0x00, 0x00, 0xff, 0x74])
               && code
                  .windows(7)
                  .any(|w| w == [0x49, 0x81, 0xc7, 0xc8, 0x03, 0x00, 0x00])
         })
      })
      .collect::<Vec<_>>();
   if candidates.is_empty() || candidates.len() > ORIGINAL_NAMED.len() {
      log::warn!(
         "div rows: Div::id((&str, u64)) found {} candidates, expected 1 to {}; leaving tag pills stock",
         candidates.len(),
         ORIGINAL_NAMED.len()
      );
      return;
   }
   let prologue = phoenix_hook::pattern::Pattern::new(
      "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE 0F 10 02 48 8B 42 10 C6 44 24 08 05",
   );
   let detours = [
      detour_named_0 as *const () as usize,
      detour_named_1 as *const () as usize,
      detour_named_2 as *const () as usize,
   ];
   for (index, &func) in candidates.iter().enumerate() {
      // SAFETY: constructor time, before Discord's threads. The trampoline is
      // published before the entry patch, and the candidate has the checked
      // prologue and sentinel sequence.
      let hooked = unsafe {
         image.hook_entry_with(
            func,
            prologue,
            NAMED_PREFIX.len(),
            detours[index],
            |trampoline| {
               // SAFETY: the trampoline replays the displaced prologue.
               let original = std::mem::transmute::<usize, IdNamedFn>(trampoline);
               let _ = ORIGINAL_NAMED[index].set(original);
            },
         )
      };
      match hooked {
         Ok(_) => log::info!("div rows: NamedInteger tag hide hooked @ {func:#x}"),
         Err(err) => log::warn!("div rows: NamedInteger @ {func:#x}: {err}"),
      }
   }
}

/// The generic `ElementId::Name` builder is shared by message badges, account
/// popout rows and menu rows. Its Div core lands at `out+0x1d0`, so the full
/// classifier applies to every id built through it.
fn install_message_badge(image: &Image<'static>) {
   // The generic `ElementId::Name` builder copies its Div core to `out+0x1d0`.
   // Its 15-byte entry plus that copy identifies it on the supported build.
   const PREFIX: [u8; 15] = [
      0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x81, 0xEC, 0x70, 0x01, 0x00, 0x00, 0x48, 0x89, 0xCB,
   ];
   let candidates = crate::locs::find_bytes(image, "scan:divhide-message-badge", &PREFIX)
      .into_iter()
      .filter(|&func| image.is_function(func))
      .filter(|&func| {
         image.read(func, 0x240).is_some_and(|code| {
            code
               .windows(7)
               .any(|w| w == [0x49, 0x8d, 0xbe, 0xd0, 0x01, 0x00, 0x00])
         })
      })
      .collect::<Vec<_>>();
   if candidates.len() != 1 {
      log::warn!(
         "div rows: message badge builder found {} candidates, expected 1",
         candidates.len()
      );
      return;
   }
   let func = candidates[0];
   // 15 bytes of the entry make the displaced span long enough for an
   // absolute jump and end on an instruction boundary.
   let prologue =
      phoenix_hook::pattern::Pattern::new("41 57 41 56 53 48 81 EC 70 01 00 00 48 89 CB");
   // SAFETY: constructor time, before Discord's threads. The builder bounds
   // and the Div-core copy sequence are checked above.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         prologue,
         15,
         detour_message_badge as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, IdMessageFn>(trampoline);
            let _ = ORIGINAL_MESSAGE_BADGE.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("div rows: message badge hide hooked @ {func:#x}"),
      Err(err) => log::warn!("div rows: message badge @ {func:#x}: {err}"),
   }
}

unsafe extern "C" fn detour_message_badge(
   out: *mut u8,
   name_ptr: *const u8,
   name_len: usize,
   props: *mut u8,
) -> *mut u8 {
   let hidden = catch_unwind(AssertUnwindSafe(|| {
      if name_ptr.is_null()
         || (name_ptr as usize) < 0x10000
         || (name_ptr as usize) >> 47 != 0
         || name_len == 0
         || name_len >= 64
      {
         return false;
      }
      // SAFETY: the caller's name is live for the call.
      let name = unsafe { std::slice::from_raw_parts(name_ptr, name_len) };
      classify(name, config::flags())
   }))
   .unwrap_or_default();
   // SAFETY: forwards the builder's own arguments to the original.
   let ret = unsafe { ORIGINAL_MESSAGE_BADGE.wait()(out, name_ptr, name_len, props) };
   if hidden && !ret.is_null() {
      let _ = catch_unwind(AssertUnwindSafe(|| {
         // SAFETY: the builder copies its Div core to `out+0x1d0`; the
         // offset is checked at install time and the sum cannot wrap.
         if let Some(div) = (ret as usize).checked_add(0x1d0) {
            apply_style(div as *mut u8);
         }
      }));
   }
   ret
}

unsafe fn detour_named_with(index: usize, out: *mut u8, cx: *mut u8, tuple: *const u8) -> *mut u8 {
   let hidden = catch_unwind(AssertUnwindSafe(|| {
      let tuple_addr = tuple as usize;
      if tuple.is_null()
         || tuple_addr < 0x10000
         || tuple_addr >> 47 != 0
         || tuple_addr.checked_add(8).is_none()
      {
         return false;
      }
      // SAFETY: the caller's tuple is live for the call and holds
      // `{name ptr, name len, u64}`.
      let ptr = unsafe { std::ptr::read_unaligned(tuple.cast::<usize>()) };
      // SAFETY: the length word is inside the same live tuple.
      let len = unsafe { std::ptr::read_unaligned(tuple.add(8).cast::<usize>()) };
      if ptr < 0x10000 || ptr >> 47 != 0 || len == 0 || len >= 64 {
         return false;
      }
      // SAFETY: the tuple's name is live for the call.
      let name = unsafe { std::slice::from_raw_parts(ptr as *const u8, len) };
      classify(name, config::flags())
   }))
   .unwrap_or_default();
   // SAFETY: forwards the caller's own arguments to the original.
   let ret = unsafe { ORIGINAL_NAMED[index].wait()(out, cx, tuple) };
   if hidden {
      let _ = catch_unwind(AssertUnwindSafe(|| apply_style(ret)));
   }
   ret
}

unsafe extern "C" fn detour_named_0(out: *mut u8, cx: *mut u8, tuple: *const u8) -> *mut u8 {
   // SAFETY: this detour replaced the first NamedInteger entry.
   unsafe { detour_named_with(0, out, cx, tuple) }
}

unsafe extern "C" fn detour_named_1(out: *mut u8, cx: *mut u8, tuple: *const u8) -> *mut u8 {
   // SAFETY: this detour replaced the second NamedInteger entry.
   unsafe { detour_named_with(1, out, cx, tuple) }
}

unsafe extern "C" fn detour_named_2(out: *mut u8, cx: *mut u8, tuple: *const u8) -> *mut u8 {
   // SAFETY: this detour replaced the third NamedInteger entry.
   unsafe { detour_named_with(2, out, cx, tuple) }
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
/// matches. `SLEEPY_LOG_DIV_IDS=1` logs every Div id, which is useful when a
/// surface still shows. Digits are replaced, so the log holds component names
/// rather than account or channel ids. `Div::id` does not expose chat text.
fn debug_dump_path() -> Option<std::path::PathBuf> {
   let dir = crate::xdg_dir("XDG_CACHE_HOME", ".cache")?.join("discord-phoenix");
   let marker = dir.join("div-debug");
   std::fs::symlink_metadata(&marker)
      .ok()
      .filter(|meta| meta.file_type().is_file())
      .map(|_| dir.join("div-ids.log"))
}

fn ui_logging() -> bool {
   use std::sync::OnceLock;
   static ENABLED: OnceLock<bool> = OnceLock::new();
   *ENABLED.get_or_init(|| {
      std::env::var_os("SLEEPY_LOG_UI").is_some()
         || std::env::var_os("SLEEPY_LOG_DIV_IDS").is_some()
         || debug_dump_path().is_some()
   })
}

fn log_all_ids() -> bool {
   use std::sync::OnceLock;
   static ENABLED: OnceLock<bool> = OnceLock::new();
   *ENABLED.get_or_init(|| {
      std::env::var_os("SLEEPY_LOG_DIV_IDS").is_some() || debug_dump_path().is_some()
   })
}

fn ui_interest(id: &[u8]) -> bool {
   const NEEDLES: &Patterns = patterns!(
      "emoji",
      "expression",
      "quick",
      "frequent",
      "recommend",
      "react",
   );
   NEEDLES.occurs_ignore_ascii_case(id)
}

fn log_ui(id: &[u8], hidden: bool) {
   use std::{
      collections::HashSet,
      sync::{Mutex, OnceLock, PoisonError},
   };
   if !ui_logging() || (!log_all_ids() && !ui_interest(id) && !hidden) {
      return;
   }
   static SEEN: OnceLock<Mutex<HashSet<Vec<u8>>>> = OnceLock::new();
   let mut seen = SEEN
      .get_or_init(|| Mutex::new(HashSet::new()))
      .lock()
      .unwrap_or_else(PoisonError::into_inner);
   if seen.len() >= 512 {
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
      if let Some(path) = debug_dump_path() {
         use std::{
            io::Write,
            os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
         };
         let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&path)
            .and_then(|mut file| {
               let meta = file.metadata()?;
               // SAFETY: geteuid has no preconditions.
               if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } {
                  return Ok(());
               }
               let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
               if meta.len() > 64 * 1024 {
                  return Ok(());
               }
               writeln!(file, "{} hidden={hidden}", String::from_utf8_lossy(&clean))
            });
      }
      log::info!("ui id: {} hidden={hidden}", String::from_utf8_lossy(&clean));
   }
}

/// Voice & Video settings surfaces. They are never promo rows, and a future
/// prefix widening must not hide them.
const VOICE_SETTINGS_IDS: &Patterns = patterns!(
   "input-devices",
   "output-devices",
   "call-input-volume",
   "input-meter",
   "call-output-volume",
   "input-mode",
   "spatial-audio",
   "voice-settings",
   "noise-suppression",
   "echo-cancellation",
   "input-profile",
   "input-sensitivity",
   "push-to-talk",
   "voice-activity",
   "select-input",
   "select-output",
   "select-camera",
   "device-none",
);

/// The Voice & Video page wraps each settings category in a 23-byte
/// `voice-category-anchor-0`..`-6` Div. The channel list's Active Now anchor
/// carries a longer channel id, so only those seven single-digit settings
/// anchors stay visible under `voiceSummary`.
fn is_voice_settings_anchor(id: &[u8]) -> bool {
   const PREFIX: &[u8] = b"voice-category-anchor-";
   id.strip_prefix(PREFIX)
      .is_some_and(|rest| matches!(rest, [b'0'..=b'6']))
}

fn classify(id: &[u8], settings: config::Flags) -> bool {
   // All callers only need the final decision. Promo rows already include
   // Orb surfaces, so never scan those prefixes twice.
   let hidden = !VOICE_SETTINGS_IDS.matches_prefix(id)
      && ((settings.voice_summary
         && (id.starts_with(b"voice-summary")
            || (id.starts_with(b"voice-category-anchor") && !is_voice_settings_anchor(id))))
         || (settings.composer_buttons && COMPOSER_PREFIXES.matches_prefix(id))
         || (settings.staff_tag && is_staff(id))
         || (settings.server_tags && is_server_tag(id))
         || (settings.server_boost && is_boost(id))
         || (settings.server_shop && is_shop(id))
         || (settings.promo_rows && is_row(id))
         || (!settings.promo_rows && settings.orbs && is_orb(id))
         || (settings.profile_decorations && is_decoration(id))
         || (settings.profile_dividers && is_profile_divider(id)));
   log_ui(id, hidden);
   hidden
}

fn apply_style(ret: *mut u8) {
   let ret_addr = ret as usize;
   if ret.is_null() || ret_addr < 0x10000 || ret_addr >> 47 != 0 {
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
   // SAFETY: `display` was read from this build's StyleRefinement.
   unsafe { *style.add(DISPLAY.load(Ordering::Acquire)) = 3 };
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
   let hidden = catch_unwind(AssertUnwindSafe(|| {
      if id_ptr.is_null()
         || (id_ptr as usize) < 0x10000
         || (id_ptr as usize) >> 47 != 0
         || id_len == 0
         || id_len >= 64
      {
         false
      } else {
         // SAFETY: Div::id's id argument is live for the duration of this call.
         let id = unsafe { std::slice::from_raw_parts(id_ptr, id_len) };
         classify(id, config::flags())
      }
   }))
   .unwrap_or_default();
   // SAFETY: forwards Div::id's own arguments.
   let ret = unsafe { original(out, div, id_ptr, id_len) };
   if hidden {
      let _ = catch_unwind(AssertUnwindSafe(|| apply_style(ret)));
   }
   ret
}

/// The SmolStr tags for a static name and for a heap `Arc<str>` name. Tags
/// 0..=23 are an inline name: the tag is the length and the bytes follow it.
/// Both pointer tags store a pointer and length at the same offsets.
const STATIC_STR_TAG: u8 = 0x18;
const HEAP_STR_TAG: u8 = 0x19;
const INLINE_MAX_LEN: u8 = 23;

/// Reads an `ElementId` name. `ElementId` is a 0x28-byte enum: the
/// discriminant is the first byte, `Name` (2) carries a SmolStr at `+8`, and
/// `NamedInteger` (5) carries a u64 at `+8` and the SmolStr at `+0x10`. The
/// SmolStr is a tag byte, then a pointer and length on the next 16 bytes.
/// Tags 0..=23 are an inline name: the tag is the length and the bytes follow
/// it. Static names (tag `0x18`) point into the image's rodata; heap
/// `Arc<str>` names (tag `0x19`) point into caller-owned memory. All three are
/// live for the `Div::id` call.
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
   let tag = unsafe { *id.add(tag_at) };
   if tag <= INLINE_MAX_LEN {
      // Inline names keep their bytes in the struct, right after the length
      // byte, so they stay live for the Div::id call.
      let len = usize::from(tag);
      if len == 0 {
         return None;
      }
      // SAFETY: the bytes are inside the same live struct.
      return Some(unsafe { std::slice::from_raw_parts(id.add(tag_at + 1), len) });
   }
   if tag != STATIC_STR_TAG && tag != HEAP_STR_TAG {
      return None;
   }
   // SAFETY: the pointer word is inside the same live struct.
   let ptr = unsafe { std::ptr::read_unaligned(id.add(ptr_at).cast::<usize>()) };
   // SAFETY: the length word is inside the same live struct.
   let len = unsafe { std::ptr::read_unaligned(id.add(len_at).cast::<usize>()) };
   if ptr == 0 || len == 0 || len >= 64 {
      return None;
   }
   if tag == HEAP_STR_TAG {
      // The heap SmolStr points at an `ArcInner<str>`: two reference
      // counters followed by the string bytes at `+16`. Reject anything
      // outside the canonical user range instead of trusting a wild pointer.
      let data = ptr.checked_add(16)?;
      let data_end = data.checked_add(len)?;
      if ptr < 0x10000 || ptr >> 47 != 0 {
         return None;
      }
      if data < 0x10000 || data >> 47 != 0 || data_end >= 0x0000_8000_0000_0000 {
         return None;
      }
      // SAFETY: a live heap SmolStr for this call; the string is immutable.
      return Some(unsafe { std::slice::from_raw_parts(data as *const u8, len) });
   }
   let end = ptr.checked_add(len)?;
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

unsafe extern "C" fn detour_elem_a(out: *mut u8, div: *mut u8, id: *const u8) -> *mut u8 {
   // SAFETY: this detour replaced the first ElementId monomorphization.
   unsafe { detour_elem(out, div, id, &ORIGINAL_ELEM[0]) }
}

unsafe extern "C" fn detour_elem_b(out: *mut u8, div: *mut u8, id: *const u8) -> *mut u8 {
   // SAFETY: this detour replaced the second ElementId monomorphization.
   unsafe { detour_elem(out, div, id, &ORIGINAL_ELEM[1]) }
}

unsafe fn detour_elem(
   out: *mut u8,
   div: *mut u8,
   id: *const u8,
   original: &OnceLock<IdElemFn>,
) -> *mut u8 {
   let hidden = catch_unwind(AssertUnwindSafe(|| {
      let image = IMAGE.load(Ordering::Acquire);
      let id_addr = id as usize;
      if id.is_null() || id_addr < 0x10000 || id_addr >> 47 != 0 || image.is_null() {
         false
      } else {
         // SAFETY: Div::id(ElementId) passes a live id struct, and `image` is
         // the descriptor stored at install.
         let name = unsafe { element_name(id, &*image) };
         name.is_some_and(|name| classify(name, config::flags()))
      }
   }))
   .unwrap_or_default();
   let original = *original.wait();
   // SAFETY: forwards Div::id(ElementId)'s own arguments.
   let ret = unsafe { original(out, div, id) };
   // A non-name variant has no readable id, so leave its style alone rather
   // than hiding an emoji or reaction element.
   if hidden {
      let _ = catch_unwind(AssertUnwindSafe(|| {
         apply_style(ret);
      }));
   }
   ret
}

#[cfg(test)]
mod tests {
   use super::{
      Image, classify, divider_jump, element_name, is_boost, is_decoration, is_orb,
      is_profile_divider, is_row, is_server_tag, is_shop, is_staff,
   };
   use crate::config;

   #[test]
   fn prefix_exceptions_survive_the_broader_word_checks() {
      let shops = config::Flags {
         server_shop: true,
         ..config::Flags::default()
      };
      let boosts = config::Flags {
         server_boost: true,
         ..config::Flags::default()
      };
      assert!(classify(b"channel-list-shop-preview", shops));
      assert!(classify(b"channel-list-boost-progress", boosts));
      assert!(!classify(b"channel-list-shop-preview", boosts));
      assert!(!classify(b"channel-list-boost-progress", shops));
      for prefix in ["channel-", "user-", "guild-member-", "dm-", "member-"] {
         let id = format!("{prefix}myBoostShop");
         assert!(!classify(id.as_bytes(), shops));
         assert!(!classify(id.as_bytes(), boosts));
      }
      assert!(classify(b"HostShopCard", shops));
      assert!(classify(b"HostBoostCard", boosts));
      assert!(!classify(b"input-profiles-shop", shops));
      assert!(!classify(b"voice-settings-boost", boosts));
   }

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
         &b"profile-card-banner-art"[..],
         &b"profile-card-banner"[..],
         &b"profile-card-frame-back"[..],
         &b"profile-card-frame-12"[..],
         &b"profile-card-effect-3"[..],
         &b"profile-embed-frame-7"[..],
         &b"identity-embed-badges"[..],
         &b"identity-badge-2"[..],
         &b"profile-badges"[..],
         &b"profile_badge_row"[..],
         &b"profile-card-badges"[..],
         &b"profile-embed-badges-unread-dot"[..],
         &b"username-badges-row"[..],
         &b"acct-badges-count"[..],
         &b"account-badges-list-item"[..],
         &b"acct-edit"[..],
         &b"account-edit-list-item"[..],
      ] {
         assert!(
            is_decoration(id),
            "{:?} was kept",
            String::from_utf8_lossy(id)
         );
      }
      for id in [
         &b"channel-1"[..],
         &b"dm-friends"[..],
         &b"settings-row"[..],
         &b"unread-badge"[..],
         &b"notification-badge"[..],
         &b"us-profile-card"[..],
         &b"us-profile-card-list"[..],
         &b"us-profile-card-list-item"[..],
         &b"profile-card-avatar"[..],
         &b"profile-card-header"[..],
         &b"profile-card-body"[..],
         &b"profile-card-name"[..],
         &b"profile-embed-display-name-row"[..],
         &b"profile-embed-avatar"[..],
      ] {
         assert!(
            !is_decoration(id),
            "{:?} was hidden",
            String::from_utf8_lossy(id)
         );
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
   fn hides_promo_upsells_and_popups_without_touching_real_rows() {
      for id in [
         &b"outbound-promotion-banner"[..],
         &b"promotion-banner"[..],
         &b"promotions-card"[..],
         &b"inbound-promo-add-payment"[..],
         &b"sale-promo"[..],
         &b"acct-upsell-nitro"[..],
         &b"profile_upsell.account_popout"[..],
         &b"animated-profile-upsell"[..],
         &b"guild-cap-upsell"[..],
         &b"badge-popout-upsell"[..],
         &b"gift-reminder-nagbar"[..],
         &b"shop-nagbar-offer"[..],
         &b"gift-button-coachmark"[..],
         &b"badges-coachmark"[..],
         &b"account-popout-widget-coachmark"[..],
         &b"nitro-marketing-popover"[..],
         &b"premium-offer-popover"[..],
         &b"churn-user-offer"[..],
         &b"offer-badge-1"[..],
         &b"cobalt-trial-plan"[..],
         &b"reverse-trial"[..],
         &b"gift-customization-banner"[..],
         &b"marketing-page-banner"[..],
         &b"boost-marketing-promotion"[..],
         &b"billing-settings-banner"[..],
         &b"family-center-banner"[..],
         &b"GiftNitroBanner"[..],
         &b"GiftPromoBanner"[..],
         &b"PremiumOfferPopover"[..],
         &b"GiftButtonCoachmark"[..],
         &b"wys-trial-divider"[..],
         &b"checkout-trial-plan"[..],
         &b"reactivation-offers"[..],
      ] {
         assert!(is_row(id), "{:?} was kept", String::from_utf8_lossy(id));
      }
      for id in [
         &b"dm-friends"[..],
         &b"channel-1"[..],
         &b"member-row-1"[..],
         &b"settings-row"[..],
         &b"settings-voice"[..],
         &b"voice-settings"[..],
         &b"profile-card-header"[..],
         &b"profile-banner"[..],
         &b"component-divider-1"[..],
         &b"divider-hold"[..],
         &b"raid-nagbar-guild-icon"[..],
         &b"banner-lockdownraid-nagbar"[..],
         &b"popup-bridge"[..],
         &b"message-reminder"[..],
         &b"custom-reminder"[..],
         &b"clips-reminder"[..],
         &b"industrial"[..],
      ] {
         assert!(!is_row(id), "{:?} was hidden", String::from_utf8_lossy(id));
      }
   }

   #[test]
   fn orbs_switch_hides_orb_surfaces_even_without_promo_rows() {
      let orbs = config::Flags {
         orbs: true,
         ..config::Flags::default()
      };
      for id in [
         &b"orb-void-stage"[..],
         &b"orb-wallet"[..],
         &b"balance-orb-loop"[..],
         &b"orbs-balance"[..],
         &b"orb_void_volume"[..],
         &b"account-orb-wallet"[..],
         &b"account-orbs-list-item"[..],
         &b"acct-orbs"[..],
         &b"virtual-currency-card"[..],
      ] {
         assert!(
            classify(id, orbs),
            "{:?} was kept",
            String::from_utf8_lossy(id)
         );
      }
      assert!(!is_orb(b"orbit-card"));
      assert!(!is_orb(b"absorb"));
      assert!(!classify(b"orb-void-stage", config::Flags::default()));
      let promo = config::Flags {
         promo_rows: true,
         ..config::Flags::default()
      };
      assert!(classify(b"orb-void-stage", promo));
   }

   #[test]
   fn voice_settings_ids_are_never_hidden() {
      let all = config::Flags {
         promo_rows: true,
         composer_buttons: true,
         server_boost: true,
         server_shop: true,
         staff_tag: true,
         server_tags: true,
         profile_decorations: true,
         orbs: true,
         voice_summary: true,
         profile_dividers: true,
         ..config::Flags::default()
      };
      for id in [
         &b"input-devices"[..],
         &b"input-profiles"[..],
         &b"output-devices"[..],
         &b"call-input-volume"[..],
         &b"input-meter"[..],
         &b"call-output-volume"[..],
         &b"input-mode"[..],
         &b"spatial-audio"[..],
         &b"voice-settings"[..],
         &b"noise-suppression"[..],
         &b"echo-cancellation"[..],
         &b"input-sensitivity-auto"[..],
         &b"push-to-talk"[..],
         &b"select-output-device"[..],
         &b"device-none"[..],
      ] {
         assert!(
            !classify(id, all),
            "{:?} was hidden",
            String::from_utf8_lossy(id)
         );
      }
   }

   #[test]
   fn hides_voice_summary_and_channel_anchors_but_keeps_settings_anchors() {
      let on = config::Flags {
         voice_summary: true,
         ..config::Flags::default()
      };
      for id in [
         &b"voice-summary"[..],
         &b"voice-summary-1"[..],
         &b"voice-category-anchor"[..],
         &b"voice-category-anchor-123"[..],
      ] {
         assert!(
            classify(id, on),
            "{:?} was kept",
            String::from_utf8_lossy(id)
         );
      }
      // The Voice & Video settings category wrappers are not channel-list
      // rows; hiding them blanked the settings sections.
      for digit in b'0'..=b'6' {
         let id = [&b"voice-category-anchor-"[..], &[digit][..]].concat();
         assert!(
            !classify(&id, on),
            "{:?} was hidden",
            String::from_utf8_lossy(&id)
         );
      }
      for id in [
         &b"voice-users"[..],
         &b"voice-panel"[..],
         &b"channel-voice"[..],
      ] {
         assert!(
            !classify(id, on),
            "{:?} was hidden",
            String::from_utf8_lossy(id)
         );
      }
      let off = config::Flags::default();
      assert!(!classify(b"voice-summary", off));
      assert!(!classify(b"voice-category-anchor-123", off));
   }

   #[test]
   fn classifies_server_tag_surfaces() {
      for id in [
         &b"dm-tag"[..],
         &b"friend-tag"[..],
         &b"gdm-tags"[..],
         &b"profile-guild-tag"[..],
         &b"reply-badge"[..],
         &b"reply-tag"[..],
         &b"tag-bullet"[..],
         &b"profile-card-tag"[..],
         &b"profile-official-tag"[..],
         &b"profile-app-tag"[..],
         &b"command-tag"[..],
         &b"command-target-tag"[..],
         &b"thread-tag"[..],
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
         assert!(
            is_server_tag(id),
            "{:?} was kept",
            String::from_utf8_lossy(id)
         );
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
   fn hides_the_checkpoint_profile_promo() {
      for id in [
         &b"profile-checkpoint-123"[..],
         &b"profile-checkpoint-card"[..],
         &b"checkpoint-intro-popover-card"[..],
         &b"checkpoint-share-card-1"[..],
         &b"checkpoint-music"[..],
         &b"checkpoint-spinner"[..],
         &b"acct-checkpoint"[..],
         &b"account-checkpoint-menu"[..],
         &b"account-checkpoint-list-item"[..],
         &b"CheckpointProfileEntrypoint"[..],
         &b"CheckpointUserProfilePopoutCard"[..],
         &b"hosted-checkpoint-profile-entrypoint-1"[..],
         &b"Checkpoint2026ForwardPreview"[..],
      ] {
         assert!(is_row(id), "{:?} was kept", String::from_utf8_lossy(id));
      }
      assert!(!is_row(b"checkpointed"));
      assert!(!is_row(b"Reset Checkpoint"));
   }

   #[test]
   fn profile_divider_patch_jumps_to_the_empty_exit() {
      assert_eq!(divider_jump(0x128), [0xE9, 0x28, 0x01, 0x00, 0x00]);
   }

   #[test]
   fn matches_case_insensitive_profile_dividers_without_other_dividers() {
      for id in [
         &b"profile-voice-divider"[..],
         &b"ProfileVoiceDivider"[..],
         &b"hosted-profile-live-divider-1-2"[..],
         &b"hosted-divider-1"[..],
         &b"profile-stream-previewdivider"[..],
         &b"user-popout-game-divider"[..],
         &b"account-popout-divider-1"[..],
         &b"acct-status-divider"[..],
         &b"profile-separator"[..],
      ] {
         assert!(
            is_profile_divider(id),
            "{:?} was kept",
            String::from_utf8_lossy(id)
         );
      }
      for id in [
         &b"component-divider-1"[..],
         &b"divider-hold"[..],
         &b"profile-card-header"[..],
         &b"account-separator"[..],
         &b"clips-popout-separator"[..],
      ] {
         assert!(
            !is_profile_divider(id),
            "{:?} was hidden",
            String::from_utf8_lossy(id)
         );
      }
   }

   #[test]
   fn hides_settings_nitro_and_shop_rows() {
      for id in [
         &b"settings-nitro"[..],
         &b"settings-nitro-row"[..],
         &b"settings-shop"[..],
         &b"settings-gift"[..],
         &b"settings-subscription"[..],
         &b"settings-premium"[..],
         &b"settings-family-center"[..],
      ] {
         assert!(is_row(id), "{:?} was kept", String::from_utf8_lossy(id));
      }
      assert!(!is_row(b"settings-appearance"));
      assert!(!is_row(b"settings-voice"));
   }

   #[test]
   fn classify_applies_the_boost_promo_and_divider_switches() {
      let flags = config::Flags {
         server_boost: true,
         promo_rows: true,
         profile_dividers: true,
         ..config::Flags::default()
      };
      assert!(classify(b"bp-levels", flags));
      assert!(classify(b"bp-boost-info", flags));
      assert!(classify(b"profile-checkpoint-card", flags));
      assert!(classify(b"checkpoint-share-card-1", flags));
      assert!(classify(b"profile-voice-divider", flags));
      assert!(!classify(b"component-divider-1", flags));
      let off = config::Flags::default();
      assert!(!classify(b"bp-levels", off));
      assert!(!classify(b"profile-checkpoint-card", off));
      assert!(!classify(b"profile-voice-divider", off));
   }

   #[test]
   fn hides_only_profile_section_dividers() {
      for id in [
         &b"profile-live-divider-voice-hold-1-2"[..],
         &b"profile-live-divider-1-2-3"[..],
         &b"profile-voice-divider"[..],
         &b"profile-stream-divider"[..],
         &b"profile-stream-previewdivider"[..],
         &b"profile-online-divider"[..],
         &b"profile-role-divider"[..],
      ] {
         assert!(
            super::is_profile_divider(id),
            "{:?} was kept",
            String::from_utf8_lossy(id)
         );
      }
      for id in [
         &b"component-divider-1"[..],
         &b"divider-hold"[..],
         &b"channel-list-drop"[..],
         &b"profile-bio"[..],
      ] {
         assert!(
            !super::is_profile_divider(id),
            "{:?} was hidden",
            String::from_utf8_lossy(id)
         );
      }
   }

   #[test]
   fn classifies_boost_and_shop_families() {
      assert!(is_boost(b"guild-powerups-row"));
      assert!(is_boost(b"bp-levels"));
      assert!(is_boost(b"bp-modal-configure"));
      assert!(is_boost(b"guild-boosting-marketing"));
      assert!(is_boost(b"tab-boost"));
      assert!(is_boost(b"channel-list-boost-goal"));
      assert!(is_boost(b"boost-goal"));
      assert!(is_boost(b"Boosts"));
      assert!(is_boost(b"gb-recommended-card"));
      assert!(is_boost(b"gb-video-card"));
      assert!(is_boost(b"guild-header-coachmark"));
      assert!(is_boost(b"server-boost"));
      assert!(is_boost(b"guild-header-boost-count"));
      assert!(is_boost(b"guild-header-popout-premium-subscribe"));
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
      assert!(!is_boost(b"webp-rs"));
      assert!(!is_boost(b"abp-card"));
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

      let inline = b"server-tag-command-1";
      id[0] = 2;
      id[8] = u8::try_from(inline.len()).unwrap();
      id[9..9 + inline.len()].copy_from_slice(inline);
      // SAFETY: the inline bytes and the 0x28-byte ElementId are live here.
      assert_eq!(
         // SAFETY: the inline name is inside the live struct.
         unsafe { element_name(id.as_ptr(), &image) }.unwrap(),
         inline
      );

      let heap: std::sync::Arc<str> = std::sync::Arc::from("server-tag-command-1");
      // An `Arc<str>` pointer names the string payload, after the two
      // reference counters in `ArcInner<str>`.
      // SAFETY: `ArcInner<str>` stores the payload 16 bytes after its base.
      let heap_base = unsafe { heap.as_ptr().sub(16) };
      id[0] = 2;
      id[8] = 0x19;
      id[0x10..0x18].copy_from_slice(&(heap_base as usize).to_ne_bytes());
      id[0x18..0x20].copy_from_slice(&heap.len().to_ne_bytes());
      // SAFETY: the heap string and the 0x28-byte ElementId are live here.
      assert_eq!(
         // SAFETY: the heap name is live for this call.
         unsafe { element_name(id.as_ptr(), &image) }.unwrap(),
         heap.as_bytes()
      );

      // A malformed heap name must be rejected before the dereference. The
      // static-tag value 0x18 is a low non-null pointer, not a live string.
      id[0x10..0x18].copy_from_slice(&0x18_usize.to_ne_bytes());
      id[0x18..0x20].copy_from_slice(&4_usize.to_ne_bytes());
      // SAFETY: the same live 0x28-byte ElementId; the loader must not read
      // the low pointer.
      assert!(unsafe { element_name(id.as_ptr(), &image) }.is_none());
   }
}

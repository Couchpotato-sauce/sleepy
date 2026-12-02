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
      AtomicBool,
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
/// The emoji and reaction host-font exemption is a 2334 workaround. Build
/// 2383 is tested without it.
static EMOJI_EXEMPT: AtomicBool = AtomicBool::new(true);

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

fn starts_with_any(id: &[u8], prefixes: &[&[u8]]) -> bool {
   prefixes.iter().any(|prefix| id.starts_with(prefix))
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
   EMOJI_EXEMPT.store(
      phoenix_sigs::desktop::is_2334(image),
      Ordering::Release,
   );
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
   install_boost_section(image);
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

/// The inline Server Boosts section builder. The prologue also identifies the
/// current build's row buffer; the patch below only touches a branch whose
/// bytes and target are checked first.
const BOOST_SECTION_PREFIX: [u8; 30] = [
   0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xEC, 0x78, 0x07, 0x00,
   0x00, 0x4D, 0x89, 0xCC, 0x49, 0x89, 0xD7, 0x49, 0x89, 0xFE, 0x48, 0x89, 0x4C, 0x24,
];

/// The sidebar collects the section kinds before it lays out rows. The kind
/// branch is the primary hide; the builder patches are the fallback for a
/// build where the kind locator misses or another surface builds the section.
fn install_boost_section(image: &Image<'static>) {
   if !config::flags().server_boost {
      return;
   }
   if std::env::var_os("SLEEPY_NO_BOOST_KIND").is_none() {
      // The kind patch is primary; the builder patches below stay active as
      // a second, independent layer for any surface that still builds it.
      skip_boost_kind(image);
   }
   let hits = crate::locs::find_bytes(image, "scan:boost-section", &BOOST_SECTION_PREFIX);
   let [func] = hits.as_slice() else {
      return;
   };
   skip_boost_row(image, *func);
   if std::env::var_os("SLEEPY_NO_BOOST_HEADER").is_none() {
      skip_boost_header(image, *func);
   }
   blank_boost_label(image, *func);
   blank_boost_goal_label(image);
   skip_boost_goal_row(image);
   hide_boost_goal_selector(image);
}

/// The `GuildBoostGoal` selector feeds both the sidebar's `boost-goal` row
/// and the Guild Powerups card. The card builder calls `.flex()` after
/// `Div::id(ElementId)`, and that style call writes `display = 1` again, so
/// the ElementId hook alone leaves the card visible. The selector already has
/// a `None` path for guilds without a goal: the byte returned by its first
/// store lookup decides, and a zero falls through to the real computation.
/// Two no-op bytes make the function always take its own `None` path, which
/// removes the row and the card at the source.
const BOOST_GOAL_SELECTOR: [u8; 17] = [
   0x48, 0x8D, 0x7C, 0x24, 0x28, 0xFF, 0x15, 0xA2, 0x2E, 0x11, 0x06, 0x80, 0x7C, 0x24, 0x28, 0x00,
   0x74,
];

fn hide_boost_goal_selector(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_GOAL").is_some()
      || std::env::var_os("SLEEPY_NO_BOOST_ROWS").is_some()
   {
      return;
   }
   let hits = crate::locs::find_bytes(image, "scan:boost-goal-selector", &BOOST_GOAL_SELECTOR);
   let [site] = hits.as_slice() else {
      log::warn!("boosting: goal selector matched {} times", hits.len());
      return;
   };
   let je = site + 0x10;
   if image.read(je, 2) != Some(&[0x74, 0x18]) {
      log::warn!("boosting: goal selector branch moved");
      return;
   }
   // SAFETY: the store-lookup sequence is unique, the branch bytes are
   // checked, and the edit is two no-ops in the selector's own code path.
   match unsafe { image.write_code(je, &[0x90, 0x90]) } {
      Ok(()) => log::info!("boosting: goal selector returns none @ {je:#x}"),
      Err(err) => log::warn!("boosting: goal selector: {err}"),
   }
}

/// The channel-list sidebar pushes a `boost-goal` row from its own branch,
/// separate from the kind-0x0a Server Boosts section. The guard is
/// `test r13b, r13b; je` before the `lea rdi, [rip + "boost-goal"]` push.
/// Making the `je` unconditional skips only that row.
const BOOST_GOAL_ROW_LEA: [u8; 10] = [0x48, 0x8D, 0x3D, 0x74, 0x55, 0xDE, 0xF5, 0x6A, 0x0A, 0x5E];

fn skip_boost_goal_row(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_ROWS").is_some()
      || std::env::var_os("SLEEPY_NO_BOOST_GOAL").is_some()
   {
      return;
   }
   // The pattern is the eleven bytes before the call; the trailing byte is
   // not part of the match.
   let hits = crate::locs::find_bytes(image, "scan:boost-goal-row", &BOOST_GOAL_ROW_LEA);
   let [site] = hits.as_slice() else {
      return;
   };
   let site = *site;
   let Some(disp) = image.read(site + 3, 4).and_then(|bytes| bytes.try_into().ok()) else {
      return;
   };
   let literal = (site + 7).wrapping_add_signed(i32::from_le_bytes(disp) as isize);
   if image.read(literal, 10) != Some(&b"boost-goal"[..]) {
      return;
   }
   let Some(je) = site.checked_sub(0x2e) else {
      return;
   };
   if image.read(je - 3, 4) != Some(&[0x45, 0x84, 0xED, 0x74]) {
      return;
   }
   let Some(rel) = image.read(je + 1, 1) else {
      return;
   };
   let target = (je.cast_signed() + 2 + isize::from(rel[0].cast_signed())).cast_unsigned();
   if target <= je || !image.is_code(target) {
      return;
   }
   // SAFETY: the guard is inside the located sidebar builder, the target is
   // code, and the replacement is a one-byte unconditional jump of the same
   // length and displacement. Constructor time.
   match unsafe { image.write_code(je, &[0xEB]) } {
      Ok(()) => log::info!("boosting: goal row skipped @ {je:#x}"),
      Err(err) => log::warn!("boosting: goal row: {err}"),
   }
}

/// The Guild Powerups progress card names its default header `Boost Goal`
/// immediately before the display-header localization key. The card's root
/// id is an `ElementId`, so the two `&str` Div hooks miss it; this fallback
/// keeps the label out of view even if the ElementId hook cannot attach.
const BOOST_GOAL_LABEL: &[u8; 10] = b"Boost Goal";
const BOOST_GOAL_KEY: &[u8; 61] =
   b"GuildPowerups.SKILL_TREES_PROGRESS_BAR_SIDEBAR_DISPLAY_HEADER";

fn blank_boost_goal_label(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_GOAL").is_some()
      || std::env::var_os("SLEEPY_NO_BOOST_LABEL").is_some()
   {
      return;
   }
   let hits = crate::locs::find_bytes(image, "scan:boost-goal-key", BOOST_GOAL_KEY);
   let [key] = hits.as_slice() else {
      return;
   };
   let Some(label) = key.checked_sub(BOOST_GOAL_LABEL.len()) else {
      return;
   };
   if image.read(label, BOOST_GOAL_LABEL.len()) != Some(&BOOST_GOAL_LABEL[..]) {
      return;
   }
   // SAFETY: the literal is a mapped read-only string, the key and label
   // bytes are checked above, and this runs from the constructor.
   match unsafe { image.write_code(label, b"          ") } {
      Ok(()) => log::info!("boosting: goal label blanked @ {label:#x}"),
      Err(err) => log::warn!("boosting: goal label: {err}"),
   }
}

/// The sidebar collects its section kinds into a vector before it lays out
/// rows. `test $8, %al; je ...` appends kind `0x0a` (Server Boosts) when the
/// guild advertises boosts. Making the branch unconditional skips only that
/// append, so the kind has no layout row; the registry and every other kind
/// stay stock.
const BOOST_KIND_BRANCH: [u8; 17] = [
   0xA8, 0x08, 0x74, 0x0D, 0x48, 0x8D, 0x7C, 0x24, 0x10, 0x6A, 0x0A, 0x5E, 0xE8, 0x72, 0x66, 0x7C,
   0xF1,
];

fn skip_boost_kind(image: &Image<'static>) {
   let hits = crate::locs::find_bytes(image, "scan:boost-kind-branch", &BOOST_KIND_BRANCH);
   let [site] = hits.as_slice() else {
      log::warn!("boosting: section kind branch not found");
      return;
   };
   let site = *site;
   if !image.is_code(site) {
      log::warn!("boosting: section kind branch is not code");
      return;
   }
   let branch = site + 2;
   if image.read(branch, 2) != Some(&[0x74, 0x0D][..]) {
      log::warn!("boosting: section kind branch moved");
      return;
   }
   // The short jump's target is the instruction after the kind-0x0a append,
   // seventeen bytes past the anchor (`site + 0x11`); the anchor fixes both
   // the displacement and that landing site.
   // SAFETY: the signature and target are checked above, and this runs from
   // the constructor before Discord's threads. The replacement is a short
   // jump of the same length and target.
   match unsafe { image.write_code(branch, &[0xEB, 0x0D]) } {
      Ok(()) => log::info!("boosting: section kind skipped @ {branch:#x}"),
      Err(err) => log::warn!("boosting: section kind: {err}"),
   }
}

/// The section builder's shared label and its stock exits. Finding these from
/// their own bytes keeps the fallback independent of fixed offsets.
const BOOST_LABEL: &[u8; 13] = b"Server Boosts";
const BOOST_HEADER_EXIT: [u8; 9] = [
   0x48, 0x83, 0xA4, 0x24, 0xE0, 0x00, 0x00, 0x00, 0x00,
];
/// `cmp byte [r15], 0; jne; cmp dword [r15+0x28], -1; je empty`.
const BOOST_ROW_BADGE: [u8; 13] = [
   0x41, 0x80, 0x3F, 0x00, 0x75, 0x0B, 0x41, 0x83, 0x7F, 0x28, 0xFF, 0x0F, 0x84,
];
/// `mov rsi, r14; add rsi, 0x28; lea rdi, [rsp+0x110]; call decode;
/// cmp dword [rsp+0x110], -1; je empty`.
const BOOST_ROW_CALL: [u8; 34] = [
   0x4C, 0x89, 0xFE, 0x48, 0x83, 0xC6, 0x28, 0x48, 0x8D, 0xBC, 0x24, 0x10, 0x01, 0x00, 0x00, 0xE8,
   0xD7, 0x72, 0x0B, 0x00, 0x83, 0xBC, 0x24, 0x10, 0x01, 0x00, 0x00, 0xFF, 0x0F, 0x84, 0xBE, 0x01,
   0x00, 0x00,
];
const BOOST_EMPTY: [u8; 20] = [
   0x48, 0x83, 0x64, 0x24, 0x20, 0x00, 0x48, 0xC7, 0x44, 0x24, 0x28, 0x08, 0x00, 0x00, 0x00, 0x48,
   0x83, 0x64, 0x24, 0x30,
];
const BOOST_DECODE: [u8; 9] = [0x53, 0x48, 0x89, 0xFB, 0x83, 0x3E, 0xFF, 0x74, 0x0A];

fn section_range(image: &Image<'_>, func: usize) -> Option<(usize, usize)> {
   if let Some((start, end)) = image.function_bounds(func)
      && end > start
   {
      return Some((start, end));
   }
   // Synthetic test images carry no unwind table; production builds must
   // prove the function bounds before any search.
   cfg!(test).then_some((func, func.saturating_add(0x900)))
}

fn unique_bytes(image: &Image<'_>, start: usize, end: usize, needle: &[u8]) -> Option<usize> {
   let code = image.read(start, end.checked_sub(start)?)?;
   let mut hits = code
      .windows(needle.len())
      .enumerate()
      .filter(|(_, window)| *window == needle)
      .map(|(at, _)| start + at);
   let first = hits.next()?;
   hits.next().is_none().then_some(first)
}

/// The one `lea reg, [rip + disp]` in the builder that loads `needle`.
fn boost_lea_to(image: &Image<'_>, func: usize, needle: &[u8]) -> Option<usize> {
   let (start, end) = section_range(image, func)?;
   let code = image.read(start, end.checked_sub(start)?)?;
   if code.len() < 7 {
      return None;
   }
   let mut hits = Vec::new();
   for at in 0..=code.len().saturating_sub(7) {
      if code[at] & 0xF8 != 0x48 || code[at + 1] != 0x8D || code[at + 2] & 0xC7 != 0x05 {
         continue;
      }
      let Ok(disp) = <[u8; 4]>::try_from(&code[at + 3..at + 7]) else {
         continue;
      };
      let literal = (start + at + 7)
         .wrapping_add_signed(i32::from_le_bytes(disp) as isize);
      if image.read(literal, needle.len()) == Some(needle) {
         hits.push(start + at);
      }
   }
   (hits.len() == 1).then(|| hits[0])
}

/// Replaces the standalone `Server Boosts` label with spaces. The section
/// builder loads this literal directly, and four analytics paths concatenate
/// it with experiment ids; blanking it covers any header path that reuses it.
fn blank_boost_label(image: &Image<'static>, func: usize) {
   if std::env::var_os("SLEEPY_NO_BOOST_LABEL").is_some() {
      return;
   }
   let Some(lea) = boost_lea_to(image, func, BOOST_LABEL) else {
      return;
   };
   let Some(disp) = image.read(lea + 3, 4) else {
      return;
   };
   let literal = (lea + 7)
      .wrapping_add_signed(i32::from_le_bytes(disp.try_into().unwrap_or_default()) as isize);
   if image.read(literal, BOOST_LABEL.len()) != Some(&BOOST_LABEL[..]) {
      return;
   }
   // SAFETY: the literal is a mapped read-only string; `write_code` restores
   // the page protection and this runs from the constructor.
   match unsafe { image.write_code(literal, b"             ") } {
      Ok(()) => log::info!("boosting: label blanked @ {literal:#x}"),
      Err(err) => log::warn!("boosting: label: {err}"),
   }
}

/// Takes the builder's own empty-row path and keeps the highlight object
/// null. Both branches and their targets are located from their own bytes;
/// this changes no ABI and needs no fixed offset.
fn skip_boost_row(image: &Image<'static>, func: usize) {
   let Some((start, end)) = section_range(image, func) else {
      return;
   };
   let Some(code) = image.read(start, end.saturating_sub(start)) else {
      return;
   };
   let mut badges = code
      .windows(BOOST_ROW_BADGE.len())
      .enumerate()
      .filter(|(_, window)| *window == &BOOST_ROW_BADGE[..])
      .map(|(at, _)| start + at);
   let Some(badge) = badges.next() else {
      return;
   };
   if badges.next().is_some() {
      log::warn!("boosting: more than one row badge branch");
      return;
   }
   let Some(disp) = image.read(badge + 13, 4) else {
      return;
   };
   let badge_target = (badge + 17)
      .wrapping_add_signed(i32::from_le_bytes(disp.try_into().unwrap_or_default()) as isize);
   if image.read(badge_target, 8) != Some(&[0x45, 0x31, 0xED, 0xE9, 0xFC, 0xFB, 0xFF, 0xFF][..]) {
      log::warn!("boosting: row badge target changed");
      return;
   }
   let mut site = code
      .windows(BOOST_ROW_CALL.len())
      .enumerate()
      .filter(|(_, window)| *window == &BOOST_ROW_CALL[..])
      .map(|(at, _)| start + at + 15);
   let Some(call) = site.next() else {
      return;
   };
   if site.next().is_some() {
      log::warn!("boosting: more than one row decode call");
      return;
   }
   let Some(call_disp) = image.read(call + 1, 4) else {
      return;
   };
   let decode = (call + 5)
      .wrapping_add_signed(i32::from_le_bytes(call_disp.try_into().unwrap_or_default()) as isize);
   if image.read(decode, BOOST_DECODE.len()) != Some(&BOOST_DECODE[..]) {
      log::warn!("boosting: row decode target changed");
      return;
   }
   let Some(empty_disp) = image.read(call + 15, 4) else {
      return;
   };
   let empty = (call + 19)
      .wrapping_add_signed(i32::from_le_bytes(empty_disp.try_into().unwrap_or_default()) as isize);
   if image.read(empty, BOOST_EMPTY.len()) != Some(&BOOST_EMPTY[..]) {
      log::warn!("boosting: empty row target changed");
      return;
   }
   let Ok(badge_jump) = i32::try_from(badge_target.wrapping_sub(badge + 5)) else {
      return;
   };
   let Ok(row_jump) = i32::try_from(empty.wrapping_sub(call + 5)) else {
      return;
   };
   let mut badge_patch = [0u8; 6];
   badge_patch[0] = 0xE9;
   badge_patch[1..5].copy_from_slice(&badge_jump.to_le_bytes());
   badge_patch[5] = 0x90;
   let mut row_patch = [0u8; 5];
   row_patch[0] = 0xE9;
   row_patch[1..].copy_from_slice(&row_jump.to_le_bytes());
   // SAFETY: the signatures, call target and empty target are checked above,
   // and this runs from the constructor before Discord's threads. The jumps
   // replace branches of the same length and land on bytes the builder uses.
   // One batch parses the live mappings once for both writes.
   match unsafe { image.write_code_batch(&[(badge, &badge_patch), (call, &row_patch)]) } {
      Ok(()) => log::info!("boosting: section rows skipped @ {call:#x}"),
      Err(err) => log::warn!("boosting: section row patch: {err}"),
   }
}

/// Reaches the builder's own no-header path. The branch and exit are found
/// from their own bytes. The replacement is exactly six bytes, like the `je`
/// it replaces; a five-byte jump plus `nop` would land one byte short.
fn skip_boost_header(image: &Image<'static>, func: usize) {
   let Some((start, end)) = section_range(image, func) else {
      return;
   };
   let Some(exit) = unique_bytes(image, start, end, &BOOST_HEADER_EXIT) else {
      return;
   };
   let Some(code) = image.read(start, end.saturating_sub(start)) else {
      return;
   };
   if code.len() < 6 {
      return;
   }
   let mut sites = Vec::new();
   for at in 0..=code.len().saturating_sub(6) {
      if code[at] != 0x0F || code[at + 1] != 0x84 {
         continue;
      }
      let Ok(disp) = <[u8; 4]>::try_from(&code[at + 2..at + 6]) else {
         continue;
      };
      let target = (start + at + 6)
         .wrapping_add_signed(i32::from_le_bytes(disp) as isize);
      if target == exit {
         sites.push(start + at);
      }
   }
   let [site] = sites.as_slice() else {
      if sites.len() > 1 {
         log::warn!("boosting: more than one section header branch");
      }
      return;
   };
   let site = *site;
   let Some(distance) = exit.checked_sub(site + 5) else {
      return;
   };
   let Ok(rel) = i32::try_from(distance) else {
      return;
   };
   let mut patch = [0u8; 6];
   patch[0] = 0xE9;
   patch[1..5].copy_from_slice(&rel.to_le_bytes());
   patch[5] = 0x90;
   // SAFETY: the branch is inside the located builder and the replacement is
   // a relative jump of the same length. Constructor time.
   match unsafe { image.write_code(site, &patch) } {
      Ok(()) => log::info!("boosting: section header skipped @ {site:#x}"),
      Err(err) => log::warn!("boosting: section header: {err}"),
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

fn log_ui(id: &[u8], quick: bool, hidden: bool) {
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
         "ui id: {} quick={quick} hidden={hidden}",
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
   quick:    bool,
}

impl IdFlags {
   fn hidden(self) -> bool {
      self.row || self.composer || self.boost || self.shop || self.staff || self.tag
   }
}

fn classify(id: &[u8]) -> IdFlags {
   let flags = config::flags();
   let result = IdFlags {
      row:      flags.promo_rows && is_row(id),
      composer: flags.composer_buttons
         && COMPOSER_PREFIXES
            .iter()
            .any(|prefix| id.starts_with(prefix)),
      boost:    flags.server_boost && is_boost(id),
      shop:     flags.server_shop && is_shop(id),
      staff:    flags.staff_tag && is_staff(id),
      tag:      flags.server_tags && is_server_tag(id),
      // Keep the app font out of emoji and reaction surfaces on 2334: a Latin
      // system family can make some emoji glyphs render blank, while the
      // quick reaction slot and custom emoji images already keep working.
      // Build 2383 is tested without the exemption.
      quick:    EMOJI_EXEMPT.load(Ordering::Acquire)
         && (id.starts_with(b"quick-emoji-")
            || contains_ignore_ascii_case(id, b"emoji")
            || contains_ignore_ascii_case(id, b"reaction")
            || contains_ignore_ascii_case(id, b"expression")),
   };
   log_ui(id, result.quick, result.hidden());
   result
}

fn apply_style(ret: *mut u8, flags: IdFlags) {
   if ret.is_null() {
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
   if config::flags().system_font && !flags.quick {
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
   let flags = catch_unwind(AssertUnwindSafe(|| {
      if id_ptr.is_null() || id_len == 0 || id_len >= 64 {
         IdFlags::default()
      } else {
         // SAFETY: Div::id's id argument is live for the duration of this call.
         let id = unsafe { std::slice::from_raw_parts(id_ptr, id_len) };
         classify(id)
      }
   }))
   .unwrap_or_default();
   // SAFETY: forwards Div::id's own arguments.
   let ret = unsafe { original(out, div, id_ptr, id_len) };
   let _ = catch_unwind(AssertUnwindSafe(|| apply_style(ret, flags)));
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
   let (flags, named) = catch_unwind(AssertUnwindSafe(|| {
      let image = IMAGE.load(Ordering::Acquire);
      if id.is_null() || image.is_null() {
         (IdFlags::default(), false)
      } else {
         // SAFETY: Div::id(ElementId) passes a live id struct, and `image` is
         // the descriptor stored at install.
         let name = unsafe { element_name(id, &*image) };
         name.map_or_else(
            || (IdFlags::default(), false),
            |name| (classify(name), true),
         )
      }
   }))
   .unwrap_or_else(|_| (IdFlags::default(), false));
   let original = *ORIGINAL_ELEM.wait();
   // SAFETY: forwards Div::id(ElementId)'s own arguments.
   let ret = unsafe { original(out, div, id) };
   // A non-name variant has no readable id, so leave its style alone rather
   // than writing the font onto an emoji or reaction element.
   if named {
      let _ = catch_unwind(AssertUnwindSafe(|| apply_style(ret, flags)));
   }
   ret
}

#[cfg(test)]
mod tests {
   use super::{
      BOOST_LABEL, Image, boost_lea_to, element_name, is_boost, is_row, is_server_tag, is_shop,
      is_staff,
   };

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
   fn finds_the_boost_label_lea_from_its_target() {
      let mut code = vec![0u8; 0x900];
      let lea = 0x1100;
      let literal = 0x3000;
      code[0x100..0x103].copy_from_slice(&[0x48, 0x8D, 0x05]);
      let disp = i32::try_from(literal - (lea + 7)).expect("test displacement");
      code[0x103..0x107].copy_from_slice(&disp.to_le_bytes());
      let image = Image {
         path:          String::new(),
         build_id:      None,
         segments:      vec![
            phoenix_hook::image::Segment {
               addr:       0x1000,
               bytes:      code.into(),
               executable: true,
               writable:   false,
            },
            phoenix_hook::image::Segment {
               addr:       0x3000,
               bytes:      BOOST_LABEL.as_slice().into(),
               executable: false,
               writable:   false,
            },
         ],
         eh_frame_hdr:  None,
         arm_exidx:     None,
         pdata:         None,
         pointer_width: 8,
      };
      assert_eq!(boost_lea_to(&image, 0x1000, BOOST_LABEL), Some(lea));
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

//! Hides the DM sidebar promo rows in GPUI itself.
//!
//! `Div::id` receives every element id as a `&str` in RDX/RCX on System V.
//! When the id is one of the promo row ids, the returned Div's
//! `StyleRefinement.display` is set to `Display::None`, so GPUI removes the
//! row from layout instead of leaving an empty painted slot.

use std::sync::{
   OnceLock,
   atomic::{AtomicBool, AtomicUsize, Ordering},
};

use phoenix_hook::image::Image;

use crate::{config, font};

type IdFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8, usize) -> *mut u8;
type BoostRowFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8) -> *mut u8;
type SectionFn =
   unsafe extern "C" fn(*mut u8, usize, usize, usize, usize, usize) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL_A: OnceLock<IdFn> = OnceLock::new();
static ORIGINAL_B: OnceLock<IdFn> = OnceLock::new();
static ORIGINAL_BOOST_ROW: OnceLock<BoostRowFn> = OnceLock::new();
static ORIGINAL_SECTION: OnceLock<SectionFn> = OnceLock::new();
static BOOST_ROW_HIDDEN: AtomicBool = AtomicBool::new(false);
static SECTION_BADGE_CLEARED: AtomicBool = AtomicBool::new(false);

static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);

/// The two `Div::id(&str)` monomorphizations in 2233 share this 20-byte entry.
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
const ORB_PREFIXES: [&[u8]; 2] = [b"orbs-", b"quest-home"];

fn starts_with_any(id: &[u8], prefixes: &[&[u8]]) -> bool {
   prefixes.iter().any(|prefix| id.starts_with(prefix))
}

pub(crate) fn is_row(id: &[u8]) -> bool {
   starts_with_any(id, UPSELL_PREFIXES) || starts_with_any(id, &ORB_PREFIXES)
}

fn contains_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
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
   BOOST_IDS.contains(&id)
      || starts_with_any(id, &BOOST_PREFIXES)
      || (!is_channel_or_user_row(id) && contains_ignore_ascii_case(id, b"boost"))
}

pub(crate) fn is_shop(id: &[u8]) -> bool {
   SHOP_IDS.contains(&id)
      || starts_with_any(id, &SHOP_PREFIXES)
      || (!is_channel_or_user_row(id) && contains_ignore_ascii_case(id, b"shop"))
}

pub(crate) fn is_staff(id: &[u8]) -> bool {
   starts_with_any(id, STAFF_PREFIXES)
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
const BOOST_PREFIXES: [&[u8]; 20] = [
   b"guild-powerups",
   b"boost-goal",
   b"applied-boosts",
   b"gb-applied-",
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
const BOOST_IDS: [&[u8]; 4] = [b"Boost", b"Boosts", b"Server Boost", b"Server Boosts"];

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
const SHOP_IDS: [&[u8]; 4] = [b"Shop", b"Store", b"Server Shop", b"Server Store"];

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
   install_boost_row(image);
   install_boost_goal(image);
   install_boost_section(image);
}

/// The Server Boosts row's own builder. Discord applies the `boosts-row` id
/// from a `SharedString`, so the `Div::id(&str)` hooks above never see it.
/// The helper is shared by the action rows; its flag enables the id only for
/// the Server Boosts kind. This is the only code that references the literal.
const BOOSTS_ROW: &[u8] = b"boosts-row";

/// `push rbx; sub rsp, 0xB0; mov rbx, rdi; cmp byte ptr [rdx], 0; je ...;
/// lea rdi, [rsp+0x28]; mov ecx, 0x88; rep movsb; lea rsi, [rip+disp]`.
/// The final `lea` loads `"boosts-row"`, so its displacement identifies the
/// helper among the other rows that share this shape.
const BOOSTS_ROW_PREFIX: [u8; 31] = [
   0x53, 0x48, 0x81, 0xEC, 0xB0, 0x00, 0x00, 0x00, 0x48, 0x89, 0xFB, 0x80, 0x3A, 0x00, 0x74, 0x36,
   0x48, 0x8D, 0x7C, 0x24, 0x28, 0xB9, 0x88, 0x00, 0x00, 0x00, 0xF3, 0xA4, 0x48, 0x8D, 0x35,
];

fn find_boost_row(image: &Image<'_>) -> Option<usize> {
   let literals = crate::locs::find_bytes(image, "scan:boosts-row", BOOSTS_ROW);
   let [literal] = literals.as_slice() else {
      return None;
   };
   for &site in &crate::locs::find_bytes(image, "scan:boosts-prefix", &BOOSTS_ROW_PREFIX) {
      // The displacement follows the `48 8D 35` and is relative to the next
      // instruction, 35 bytes past the pattern start.
      let disp = i32::from_le_bytes(image.read(site + 31, 4)?.try_into().ok()?);
      if (site + 35).wrapping_add_signed(disp as isize) == *literal {
         return Some(site);
      }
   }
   None
}

/// The inline Server Boosts section builder. The prologue also identifies the
/// current build's row buffer; the patch below only touches a branch whose
/// bytes and target are checked first.
const BOOST_SECTION_PREFIX: [u8; 30] = [
   0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xEC, 0x78, 0x07, 0x00,
   0x00, 0x4D, 0x89, 0xCC, 0x49, 0x89, 0xD7, 0x49, 0x89, 0xFE, 0x48, 0x89, 0x4C, 0x24,
];

/// The section builder fills the "Server Boosts" header only when the guild
/// state's `+0x4C` byte is set. Both patches take paths the builder already
/// has for guilds without boosts, so no field is left uninitialized.
fn install_boost_section(image: &Image<'static>) {
   if !config::flags().server_boost {
      return;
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
   hook_boost_section(image, *func);
}

/// The badge is the last non-null field the section builder returns. Clear
/// both halves after the builder finishes so the caller has no icon or slot
/// to lay out. The branch patches above cannot reach this field.
fn hook_boost_section(image: &Image<'static>, func: usize) {
   const PROLOGUE: &str = "55 41 57 41 56 41 55 41 54 53 48 81 EC 78 07 00 00";
   const HOOK_LEN: usize = 17;
   // SAFETY: constructor time, before Discord's threads. Publish before the
   // entry patch so the detour never observes an empty slot.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         phoenix_hook::pattern::Pattern::new(PROLOGUE),
         HOOK_LEN,
         detour_section as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, SectionFn>(trampoline);
            let _ = ORIGINAL_SECTION.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("boosting: section builder hooked @ {func:#x}"),
      Err(err) => log::warn!("boosting: section builder: {err}"),
   }
}

unsafe extern "C" fn detour_section(
   out: *mut u8,
   a1: usize,
   a2: usize,
   a3: usize,
   a4: usize,
   a5: usize,
) -> *mut u8 {
   let original = *ORIGINAL_SECTION.wait();
   // SAFETY: forwards the builder's own arguments.
   let ret = unsafe { original(out, a1, a2, a3, a4, a5) };
   if config::flags().server_boost && !ret.is_null() {
      // SAFETY: `ret` is the section's initialized output buffer; the badge
      // fields are the two 16-byte spans at +0x18 and +0x28.
      unsafe { std::ptr::write_bytes(ret.add(0x18), 0, 0x20) };
      if !SECTION_BADGE_CLEARED.swap(true, Ordering::Relaxed) {
         log::info!("boosting: section badge cleared");
      }
   }
   ret
}

/// The section builder's shared label and its two stock exits. Finding these
/// from their own bytes avoids a fixed offset table when Discord is rebuilt.
const BOOST_LABEL: &[u8; 13] = b"Server Boosts";
const BOOST_HEADER_EXIT: [u8; 9] = [
   0x48, 0x83, 0xA4, 0x24, 0xE0, 0x00, 0x00, 0x00, 0x00,
];
const BOOST_ROW_EXIT: [u8; 8] = [0x45, 0x31, 0xED, 0xE9, 0xFC, 0xFB, 0xFF, 0xFF];
const BOOST_ROW_STOCK: [u8; 5] = [0x41, 0x80, 0x3F, 0x00, 0x75];

fn section_range(image: &Image<'_>, func: usize) -> (usize, usize) {
   match image.function_bounds(func) {
      Some((start, end)) if end > start => (start, end),
      _ => (func, func.saturating_add(0x900)),
   }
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
   let (start, end) = section_range(image, func);
   let code = image.read(start, end.checked_sub(start)?)?;
   let mut hits = Vec::new();
   for at in 0..code.len().saturating_sub(7) {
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

/// Takes the builder's normal null-content exit before it fills the row. The
/// row branch and its epilogue are found from their own bytes, so this changes
/// no ABI and needs no fixed offset.
fn skip_boost_row(image: &Image<'static>, func: usize) {
   let (start, end) = section_range(image, func);
   let Some(exit) = unique_bytes(image, start, end, &BOOST_ROW_EXIT) else {
      return;
   };
   let Some(code) = image.read(start, end.saturating_sub(start)) else {
      return;
   };
   let mut sites = code
      .windows(BOOST_ROW_STOCK.len())
      .enumerate()
      .filter(|(_, window)| *window == &BOOST_ROW_STOCK[..])
      .map(|(at, _)| start + at);
   let Some(site) = sites.next() else {
      return;
   };
   if sites.next().is_some() {
      log::warn!("boosting: more than one section row branch");
      return;
   }
   let Some(distance) = exit.checked_sub(site + 5) else {
      return;
   };
   let Ok(rel) = i32::try_from(distance) else {
      return;
   };
   let mut patch = [0u8; 5];
   patch[0] = 0xE9;
   patch[1..].copy_from_slice(&rel.to_le_bytes());
   // SAFETY: the branch is inside the located builder and the replacement is
   // a relative jump of the same length. Constructor time.
   match unsafe { image.write_code(site, &patch) } {
      Ok(()) => log::info!("boosting: section row skipped @ {site:#x}"),
      Err(err) => log::warn!("boosting: section row: {err}"),
   }
}

/// Reaches the builder's own no-header path. The branch and exit are found
/// from their own bytes. The replacement is exactly six bytes, like the `je`
/// it replaces; a five-byte jump plus `nop` would land one byte short.
fn skip_boost_header(image: &Image<'static>, func: usize) {
   let (start, end) = section_range(image, func);
   let Some(exit) = unique_bytes(image, start, end, &BOOST_HEADER_EXIT) else {
      return;
   };
   let Some(code) = image.read(start, end.saturating_sub(start)) else {
      return;
   };
   let mut sites = Vec::new();
   for at in 0..code.len().saturating_sub(6) {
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

fn install_boost_row(image: &Image<'static>) {
   let Some(func) = find_boost_row(image) else {
      return;
   };
   const PROLOGUE: &str = "53 48 81 EC B0 00 00 00";
   // `hook_entry` writes a 14-byte absolute jump, so the displaced prologue
   // must cover at least that much. These four instructions end on a boundary
   // right before the `je` and move without relocation:
   // push rbx; sub rsp, 0xB0; mov rbx, rdi; cmp byte ptr [rdx], 0.
   const HOOK_LEN: usize = 14;
   // SAFETY: constructor time, before Discord's threads. Publish before the
   // entry patch so the detour never observes an empty slot.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         phoenix_hook::pattern::Pattern::new(PROLOGUE),
         HOOK_LEN,
         detour_boost_row as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, BoostRowFn>(trampoline);
            let _ = ORIGINAL_BOOST_ROW.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("div rows: server boosts row hooked @ {func:#x}"),
      Err(err) => log::warn!("div rows: server boosts row: {err}"),
   }
}

/// The action-row list appends the `boost-goal` row when the goal resolves.
/// The branch's false path is the one every guild without a goal takes, so
/// forcing it hides the goal exactly like an unboosted guild without a
/// separate layout change.
fn install_boost_goal(image: &Image<'static>) {
   if !config::flags().server_boost || std::env::var_os("SLEEPY_NO_BOOST_GOAL").is_some() {
      return;
   }
   // test r13b, r13b; je +0x4B; lea rsi, [rsp+0x2E0].
   const BRANCH: &[u8] = &[
      0x45, 0x84, 0xED, 0x74, 0x4B, 0x48, 0x8D, 0xB4, 0x24, 0xE0, 0x02, 0x00, 0x00,
   ];
   let hits = crate::locs::find_bytes(image, "scan:boost-goal-branch", BRANCH);
   let [site] = hits.as_slice() else {
      return;
   };
   let branch = site + 3;
   if image.read(branch, 2) != Some(&[0x74, 0x4B][..]) {
      log::warn!("boosting: the goal row branch moved");
      return;
   }
   // SAFETY: the byte belongs to Discord's code and this runs from the
   // constructor before its threads; the target stays the same.
   match unsafe { image.write_code(branch, &[0xEB]) } {
      Ok(()) => log::info!("boosting: goal row skipped @ {branch:#x}"),
      Err(err) => log::warn!("boosting: goal row: {err}"),
   }
}

unsafe extern "C" fn detour_boost_row(out: *mut u8, div: *mut u8, enabled: *const u8) -> *mut u8 {
   // The same helper builds every action row; the caller sets the flag only
   // for the Server Boosts row, so only that row may be collapsed.
   // SAFETY: the caller passes a live flag byte for the duration of the call.
   let is_boost_row = !enabled.is_null() && unsafe { *enabled } != 0;
   let original = *ORIGINAL_BOOST_ROW.wait();
   // SAFETY: forwards the helper's own arguments.
   let ret = unsafe { original(out, div, enabled) };
   if is_boost_row && config::flags().server_boost && !ret.is_null() {
      let style_mut = STYLE_MUT.load(Ordering::Acquire);
      if style_mut != 0 {
         // SAFETY: the row Div was just built in `ret`.
         let style = unsafe { std::mem::transmute::<usize, StyleMutFn>(style_mut)(ret) };
         if !style.is_null() {
            // SAFETY: `display` was read from this build's StyleRefinement.
            unsafe { *style.add(DISPLAY.load(Ordering::Acquire)) = 3 };
            if !BOOST_ROW_HIDDEN.swap(true, Ordering::Relaxed) {
               log::info!("div rows: server boosts row collapsed");
            }
         }
      }
   }
   ret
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
   // Read the id before calling the original: the argument may be owned
   // storage that the original moves into the returned Div.
   let flags = config::flags();
   let (is_row, is_composer, is_boost, is_shop, is_staff, is_quick) =
      if id_ptr.is_null() || id_len == 0 || id_len >= 64 {
         (false, false, false, false, false, false)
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
         let is_quick = id.starts_with(b"quick-emoji-");
         (is_row, is_composer, is_boost, is_shop, is_staff, is_quick)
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
            if flags.system_font && !is_quick {
               // SAFETY: `style` is the live StyleRefinement this call returned.
               unsafe { font::apply(style) };
            }
         }
      }
   }
   ret
}

#[cfg(test)]
mod tests {
   use super::{BOOST_LABEL, Image, boost_lea_to, is_boost, is_row, is_shop, is_staff};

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
   fn boosts_prologue_moves_for_the_absolute_jump() {
      // push rbx; sub rsp, 0xB0; mov rbx, rdi; cmp byte ptr [rdx], 0.
      let code = [
         0x53, 0x48, 0x81, 0xEC, 0xB0, 0x00, 0x00, 0x00, 0x48, 0x89, 0xFB, 0x80, 0x3A, 0x00,
      ];
      assert!(code.len() >= 14);
      assert!(phoenix_hook::x86::relocatable(&code, 0x1000));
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
   fn classifies_boost_and_shop_families() {
      assert!(is_boost(b"guild-powerups-row"));
      assert!(is_boost(b"guild-boosting-marketing"));
      assert!(is_boost(b"tab-boost"));
      assert!(is_boost(b"channel-list-boost-goal"));
      assert!(is_boost(b"boost-goal"));
      assert!(is_boost(b"Boosts"));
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
}

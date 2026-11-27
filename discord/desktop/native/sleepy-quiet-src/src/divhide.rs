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

use crate::config;

type IdFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8, usize) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL_A: OnceLock<IdFn> = OnceLock::new();
static ORIGINAL_B: OnceLock<IdFn> = OnceLock::new();
static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);

/// The two `Div::id` monomorphizations in 2233 share this 20-byte entry.
const PROLOGUE: [u8; 20] = [
   0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xF3, 0x49, 0x89, 0xFE, 0xC6,
   0x44, 0x24, 0x08, 0x02,
];

const ROW_PREFIXES: [&[u8]; 4] = [
   b"dm-nitro-row",
   b"dm-shop-row",
   b"dm-quests",
   b"dm-family-center",
];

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
   let (is_row, is_composer, is_boost, is_shop) = if id_ptr.is_null() || id_len == 0 || id_len >= 64
   {
      (false, false, false, false)
   } else {
      // SAFETY: Div::id's id argument is live for the duration of this call.
      let id = unsafe { std::slice::from_raw_parts(id_ptr, id_len) };
      let is_row = ROW_PREFIXES.iter().any(|prefix| id.starts_with(prefix));
      let is_composer = COMPOSER_PREFIXES
         .iter()
         .any(|prefix| id.starts_with(prefix))
         || id.windows(4).any(|part| part == b"gift");
      let is_boost = BOOST_PREFIXES.iter().any(|prefix| id.starts_with(prefix));
      let is_shop = SHOP_PREFIXES.iter().any(|prefix| id.starts_with(prefix));
      if std::env::var_os("SLEEPY_LOG_DIV_IDS").is_some() {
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
      (is_row, is_composer, is_boost, is_shop)
   };
   // SAFETY: forwards Div::id's own arguments.
   let ret = unsafe { original(out, div, id_ptr, id_len) };
   let config = config::get();
   let hide = is_row && config.declutter.promo_rows
      || is_composer && config.declutter.composer_buttons
      || is_boost && config.declutter.server_boost
      || is_shop && config.declutter.server_shop;
   if hide && !ret.is_null() {
      let style_mut = STYLE_MUT.load(Ordering::Acquire);
      if style_mut != 0 {
         // SAFETY: the Div was just copied to `ret`.
         let style = unsafe { std::mem::transmute::<usize, StyleMutFn>(style_mut)(ret) };
         if !style.is_null() {
            // SAFETY: `display` was read from this build's StyleRefinement.
            unsafe { *style.add(DISPLAY.load(Ordering::Acquire)) = 3 };
         }
      }
   }
   ret
}

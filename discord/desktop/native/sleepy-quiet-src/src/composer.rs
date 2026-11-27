//! Hooks the `Div::id(SharedString)` monomorphizations.
//!
//! The composer builds some ids with `format!`, so they arrive as a
//! `SharedString` instead of a borrowed `&str`. The two other `Div::id` hooks
//! never see those ids.

use std::sync::{
   OnceLock,
   atomic::{
      AtomicUsize,
      Ordering,
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::desktop;

use crate::config;

type IdFn = unsafe extern "C" fn(*mut u8, *mut u8, *const u8) -> *mut u8;
type StyleMutFn = unsafe extern "C" fn(*mut u8) -> *mut u8;

static ORIGINAL_A: OnceLock<IdFn> = OnceLock::new();
static LOG_IDS: OnceLock<bool> = OnceLock::new();
static ORIGINAL_B: OnceLock<IdFn> = OnceLock::new();
static STYLE_MUT: AtomicUsize = AtomicUsize::new(0);
static DISPLAY: AtomicUsize = AtomicUsize::new(0);

/// The gift button's `jne` is `jne rel32` while shown and `nop; jmp rel32`
/// while hidden. Both bytes share an aligned word, so the rewrite is atomic.
const GIFT_SHOWN: [u8; 2] = [0x0F, 0x85];
const GIFT_HIDDEN: [u8; 2] = [0x90, 0xE9];

/// `movups (%rdx); mov 0x10(%rdx)` and `mov 0x10(%edx)` variants.
const PATTERNS: [&str; 2] = [
   "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE 0F 10 02 48 8B 42 10",
   "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE 0F 10 02 8B 42 10",
];

pub fn install(image: &Image<'static>) {
   let gpui = match desktop::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("composer ids: {err}");
         return;
      },
   };
   let style = match desktop::gpui_style(image, &gpui) {
      Ok(style) => style,
      Err(err) => {
         log::warn!("composer ids: {err}");
         return;
      },
   };
   STYLE_MUT.store(gpui.div_style_mut, Ordering::Release);
   DISPLAY.store(style.display, Ordering::Release);
   let mut slot = 0;
   for (index, pattern) in PATTERNS.iter().enumerate() {
      let pattern = phoenix_hook::pattern::Pattern::new(pattern);
      for func in image.scan(pattern).into_iter().take(1) {
         // The prologue ends after the 16-byte copy; its length differs
         // between the two monomorphizations.
         let (hook_len, prologue) = if index == 0 {
            (22, phoenix_hook::pattern::Pattern::new(PATTERNS[0]))
         } else {
            (21, phoenix_hook::pattern::Pattern::new(PATTERNS[1]))
         };
         crate::mark_patched_range(func, hook_len);
         let detour = if slot == 0 {
            detour_a as *const () as usize
         } else {
            detour_b as *const () as usize
         };
         // SAFETY: constructor time, before Discord's threads.
         let trampoline = match unsafe { image.hook_entry(func, prologue, hook_len, detour) } {
            Ok(trampoline) => trampoline,
            Err(err) => {
               log::warn!("composer ids: {err}");
               continue;
            },
         };
         // SAFETY: the trampoline replays the displaced prologue.
         let original = unsafe { std::mem::transmute::<usize, IdFn>(trampoline) };
         let cell = if slot == 0 { &ORIGINAL_A } else { &ORIGINAL_B };
         let _ = cell.set(original);
         log::info!("composer ids: hooked @ {func:#x}");
         slot += 1;
      }
   }
}

/// Leaves the Nitro gift button out of the composer. The button is built by
/// a branch in its own layout function, not through `Div::id`, so this
/// rewrites that branch instead of hiding a node. Like the paint layer, the
/// patch is applied at launch.
pub fn install_gift(image: &Image<'static>) {
   if !config::get().declutter.composer_buttons {
      return;
   }
   match desktop::composer_gift(image) {
      Ok(site) if image.read(site, 2) == Some(&GIFT_SHOWN[..]) => {
         crate::mark_patched_range(site, GIFT_HIDDEN.len());
         // SAFETY: the locator proved both opcode bytes share an aligned
         // word, and no Discord thread runs yet.
         match unsafe { image.write_code(site, &GIFT_HIDDEN) } {
            Ok(()) => log::info!("composer gift: hidden @ {site:#x}"),
            Err(err) => log::warn!("composer gift: {err}"),
         }
      },
      Ok(site) => log::warn!("composer gift: {site:#x} is no jne"),
      Err(err) => log::warn!("composer gift: {err}, the gift button stays"),
   }
}

unsafe extern "C" fn detour_a(out: *mut u8, div: *mut u8, id: *const u8) -> *mut u8 {
   // SAFETY: this detour replaced the first SharedString `Div::id`.
   unsafe { handle(out, div, id, *ORIGINAL_A.wait()) }
}

unsafe extern "C" fn detour_b(out: *mut u8, div: *mut u8, id: *const u8) -> *mut u8 {
   // SAFETY: this detour replaced the second SharedString `Div::id`.
   unsafe { handle(out, div, id, *ORIGINAL_B.wait()) }
}

unsafe fn handle(out: *mut u8, div: *mut u8, id: *const u8, original: IdFn) -> *mut u8 {
   let text = if id.is_null() {
      None
   } else {
      // SAFETY: the caller passes a live `SharedString`: tag, ptr, len.
      unsafe {
         let tag = *id;
         let ptr = *id.add(8).cast::<*const u8>();
         let len = *id.add(16).cast::<usize>();
         if ptr.is_null() || len == 0 || len >= 128 {
            None
         } else {
            let bytes = if tag == 0x19 { ptr.add(16) } else { ptr };
            Some(std::slice::from_raw_parts(bytes, len))
         }
      }
   };
   let flags = config::flags();
   let hide = flags.composer_buttons
      && text.is_some_and(|text| {
         if *LOG_IDS.get_or_init(|| std::env::var_os("SLEEPY_LOG_DIV_IDS").is_some()) {
            let text = String::from_utf8_lossy(text);
            if text.contains("composer") || text.contains("gift") || text.contains("voice") {
               log::info!("composer id: {}", text.escape_debug());
            }
         }
         text.starts_with(b"composer-but")
            || text.starts_with(b"gift-button")
            || text.starts_with(b"gift-box")
            || text.starts_with(b"gift-icon")
            || text.starts_with(b"voice-message-send")
      });
   // SAFETY: forwards Div::id's own arguments.
   let ret = unsafe { original(out, div, id) };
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

//! Diagnostic hook: logs the ids and labels of Mana buttons built into the
//! composer. Off unless `SLEEPY_LOG_BUTTONS` is set.

use std::sync::OnceLock;

use phoenix_hook::image::Image;
use phoenix_sigs::desktop;

type ButtonNewFn = unsafe extern "C" fn(*mut u8, *const u8, usize, *const u8) -> *mut u8;

static ORIGINAL: OnceLock<ButtonNewFn> = OnceLock::new();

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_LOG_BUTTONS").is_none() {
      return;
   }
   let gpui = match desktop::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("button probe: {err}");
         return;
      },
   };
   // `Button::new` starts with a fixed 14-byte copy sequence, not the generic
   // frame prologue.
   const HOOK: usize = 14;
   let prologue = phoenix_hook::pattern::Pattern::new(
      "48 89 F8 48 8B 79 10 48 89 B8 D0 01 00 00",
   );
   crate::mark_patched_range(gpui.button_new, HOOK);
   // SAFETY: constructor time, before Discord's threads.
   let trampoline = match unsafe {
      image.hook_entry(
         gpui.button_new,
         prologue,
         HOOK,
         detour as *const () as usize,
      )
   } {
      Ok(trampoline) => trampoline,
      Err(err) => {
         log::warn!("button probe: {err}");
         return;
      },
   };
   // SAFETY: the trampoline replays the displaced prologue.
   let original = unsafe { std::mem::transmute::<usize, ButtonNewFn>(trampoline) };
   let _ = ORIGINAL.set(original);
   log::info!("button probe: hooked @ {:#x}", gpui.button_new);
}

unsafe extern "C" fn detour(
   out: *mut u8,
   id_ptr: *const u8,
   id_len: usize,
   label: *const u8,
) -> *mut u8 {
   if !id_ptr.is_null() && id_len > 0 && id_len < 96 && !label.is_null() {
      // SAFETY: both arguments are live for the constructor call.
      let id = unsafe { std::slice::from_raw_parts(id_ptr, id_len) };
      // SAFETY: Button's label is a `SharedString`: tag, padding, ptr, len.
      let text = unsafe {
         let tag = *label;
         let ptr = *label.add(8).cast::<*const u8>();
         let len = *label.add(16).cast::<usize>();
         if ptr.is_null() || len == 0 || len >= 128 {
            None
         } else {
            let bytes = if tag == 0x19 { ptr.add(16) } else { ptr };
            Some(std::slice::from_raw_parts(bytes, len))
         }
      };
      static LOGGED: OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
         OnceLock::new();
      let line = format!(
         "{} label: {}",
         String::from_utf8_lossy(id).escape_debug(),
         text.map_or_else(
            || "<none>".to_owned(),
            |text| String::from_utf8_lossy(text).escape_debug().to_string()
         )
      );
      let mut seen = LOGGED
         .get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
         .lock()
         .unwrap_or_else(std::sync::PoisonError::into_inner);
      if seen.insert(line.clone()) {
         log::info!("button id: {line}");
      }
   }
   let original = *ORIGINAL.wait();
   // SAFETY: forwards Button::new's own arguments.
   unsafe { original(out, id_ptr, id_len, label) }
}

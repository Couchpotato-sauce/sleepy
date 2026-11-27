//! A native **Sleepy** tab in Desktop Phoenix's User Settings.
//!
//! The page is injected the same way the earlier settings-page design is: page 24 (`Phoenix`) is
//! relabeled, its visibility guard is widened, and `host::section` is hooked
//! so the page renders a small set of native Mana switches. Each switch writes
//! its key to `quiet.json`; the filters reload it while Discord runs.
//!
//! The GPUI bindings are a trimmed copy of the desktop runtime GPUI bindings:
//! only `Div`, `TextBlock` and `Switch` are resolved, and toggling a switch
//! calls [`config::set_bool`] instead of a plugin runtime.

use std::{
   ffi::c_void,
   mem::size_of,
   ptr,
   sync::{
      LazyLock,
      Mutex,
      OnceLock,
      PoisonError,
      atomic::{
         AtomicUsize,
         Ordering,
      },
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::desktop::{
   self,
   SettingsLayout,
   layout,
};

use self::gpui::RawAnyElement;
use crate::config;

const PAGE: u8 = 24;
/// The preview switch is a developer aid; read it once instead of on every
/// section render.
static PREVIEW: OnceLock<bool> = OnceLock::new();
/// `Phoenix` is seven bytes; the settings label is patched in place.
const NEW_LABEL: &[u8] = b"Sleepy ";

type SectionFn = unsafe extern "C" fn(
   sret: *mut RawAnyElement,
   host_state: *mut c_void,
   host_data: *mut c_void,
   host_vtable: *const c_void,
   window: *mut c_void,
   cx: *mut c_void,
) -> *mut RawAnyElement;

static ORIGINAL: OnceLock<SectionFn> = OnceLock::new();
static PAGE_OFFSET: AtomicUsize = AtomicUsize::new(0);

pub fn install(image: &Image<'static>) {
   patch_label(image);
   patch_visibility(image);
   if gpui::locate(image) {
      hook_section(image);
   }
}

fn patch_label(image: &Image<'static>) {
   let label = match desktop::settings_label_parts(image) {
      Ok(label) => label,
      Err(err) => {
         log::warn!("settings: {err}, leaving the sidebar label");
         return;
      },
   };
   // SAFETY: exact-length `.rodata` string patch before Discord's threads run.
   match unsafe { image.write_code(label.name, NEW_LABEL) } {
      Ok(()) => log::info!("settings: relabeled page 24 to Sleepy"),
      Err(err) => log::warn!("settings: relabel failed: {err}"),
   }
}

fn patch_visibility(image: &Image<'static>) {
   let limit = match desktop::settings_visibility(image) {
      Ok(limit) => limit,
      Err(err) => {
         log::warn!("settings: {err}, leaving the page hidden");
         return;
      },
   };
   // `0x0f` -> `0x0e` excludes page 24 from the gated switch, so
   // `is_page_visible(24)` returns true.
   crate::mark_patched_range(limit, 1);
   // SAFETY: single-byte immediate in `.text`, written from the constructor.
   match unsafe { image.write_code(limit, &[0x0E]) } {
      Ok(()) => log::info!("settings: page 24 visibility unlocked"),
      Err(err) => log::warn!("settings: visibility patch failed: {err}"),
   }
}

fn hook_section(image: &Image<'static>) {
   let section = match desktop::settings_section(image) {
      Ok(section) => section,
      Err(err) => {
         log::warn!("settings: {err}, skipping the section hook");
         return;
      },
   };
   PAGE_OFFSET.store(section.page_offset, Ordering::Release);
   let pro = desktop::Prologues::of(phoenix_hook::x86::Abi::of(image)).frame;
   crate::mark_patched_range(section.func, pro.len);
   // SAFETY: runs from the constructor before Discord's threads; the detour
   // matches `host::section`'s six-argument sret ABI.
   let trampoline = match unsafe {
      image.hook_entry(
         section.func,
         pro.pattern,
         pro.len,
         section_detour as *const () as usize,
      )
   } {
      Ok(trampoline) => trampoline,
      Err(err) => {
         log::warn!("settings: section hook failed: {err}");
         return;
      },
   };
   // SAFETY: the trampoline replays the displaced prologue.
   let original = unsafe { std::mem::transmute::<usize, SectionFn>(trampoline) };
   let _ = ORIGINAL.set(original);
   log::info!(
      "settings: hooked section render @ {:#x} (page offset {:#x})",
      section.func,
      section.page_offset
   );
}

unsafe extern "C" fn section_detour(
   sret: *mut RawAnyElement,
   host_state: *mut c_void,
   host_data: *mut c_void,
   host_vtable: *const c_void,
   window: *mut c_void,
   cx: *mut c_void,
) -> *mut RawAnyElement {
   let page = if host_state.is_null() {
      u8::MAX
   } else {
      // SAFETY: `host_state` is Discord's live HostState for this render.
      unsafe { *host_state.cast::<u8>().add(PAGE_OFFSET.load(Ordering::Acquire)) }
   };
   let preview = *PREVIEW.get_or_init(|| std::env::var_os("SLEEPY_SETTINGS_PREVIEW").is_some());
   if !sret.is_null() && (page == PAGE || preview) && gpui::render_page(sret) {
      return sret;
   }
   let Some(original) = ORIGINAL.get().copied() else {
      return sret;
   };
   // SAFETY: forwards all arguments verbatim to the original section renderer.
   unsafe { original(sret, host_state, host_data, host_vtable, window, cx) }
}

mod gpui {
   use super::*;

   /// `gpui::SharedString`: tag `0x18` static, `0x19` `Arc<str>`.
   #[repr(C)]
   pub struct SharedString {
      tag: u8,
      _pad: [u8; 7],
      ptr: *const u8,
      len: usize,
   }

   impl SharedString {
      fn from_str(value: &str) -> Self {
         let Some(symbols) = SYMBOLS.get() else {
            return Self::from_static(intern(value));
         };
         // SAFETY: Discord's allocator, with the layout its `Arc<str>` drop
         // frees: two counts, then the bytes padded to 8.
         let inner = unsafe { (symbols.alloc_or_oom)(8, 16 + value.len()) };
         if inner.is_null() {
            return Self::from_static(intern(value));
         }
         // SAFETY: `inner` holds `16 + value.len()` bytes aligned to 8.
         unsafe {
            inner.cast::<[usize; 2]>().write([1, 1]);
            ptr::copy_nonoverlapping(value.as_ptr(), inner.add(16), value.len());
         }
         Self {
            tag: 0x19,
            _pad: [0; 7],
            ptr: inner.cast_const(),
            len: value.len(),
         }
      }

      const fn from_static(value: &'static str) -> Self {
         Self {
            tag: 0x18,
            _pad: [0; 7],
            ptr: value.as_ptr(),
            len: value.len(),
         }
      }
   }

   fn intern(value: &str) -> &'static str {
      static INTERNED: LazyLock<Mutex<std::collections::HashSet<&'static str>>> =
         LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));
      let mut set = INTERNED.lock().unwrap_or_else(PoisonError::into_inner);
      if let Some(&existing) = set.get(value) {
         return existing;
      }
      let leaked: &'static str = Box::leak(value.to_owned().into_boxed_str());
      set.insert(leaked);
      leaked
   }

   #[repr(C, align(16))]
   pub struct Scratch<const N: usize>([u8; N]);

   impl<const N: usize> Scratch<N> {
      const fn zeroed() -> Self {
         Self([0; N])
      }

      fn put<T>(&mut self, at: usize, value: T) {
         if at + size_of::<T>() <= N {
            // SAFETY: in bounds of `self.0`, checked above.
            unsafe {
               self.0
                  .as_mut_ptr()
                  .add(at)
                  .cast::<T>()
                  .write_unaligned(value);
            }
         }
      }
   }

   pub type RawDiv = Scratch<{ layout::DIV_CAP }>;
   type RawSwitch = Scratch<{ layout::SCRATCH_CAP }>;

   #[repr(C, align(8))]
   pub struct RawAnyElement([u8; layout::ANY_ELEMENT]);

   #[repr(C)]
   struct RcInner {
      strong: usize,
      weak: usize,
      action_id: u64,
   }

   #[repr(C)]
   struct RcFnVtbl {
      drop_in_place: *const c_void,
      size: usize,
      align: usize,
      call_once: *const c_void,
      call_mut: *const c_void,
      call: *const c_void,
      extra: *const c_void,
   }

   // SAFETY: the vtable holds only function pointers and plain integers.
   unsafe impl Sync for RcFnVtbl {}

   /// The payload is a plain `u64` action id, so dropping it needs no work.
   unsafe fn drop_action(_: *mut c_void) {}

   static SWITCH_FN_VTBL: RcFnVtbl = RcFnVtbl {
      drop_in_place: drop_action as *const () as *const c_void,
      size: size_of::<u64>(),
      align: align_of::<u64>(),
      call_once: switch_callback as *const c_void,
      call_mut: switch_callback as *const c_void,
      call: switch_callback as *const c_void,
      extra: ptr::null(),
   };

   type DivNewFn = unsafe extern "C" fn(*mut RawDiv, *const c_void) -> *mut RawDiv;
   type DivMutFn = unsafe extern "C" fn(*mut RawDiv, *mut RawDiv) -> *mut RawDiv;
   type DivStyleMutFn = unsafe extern "C" fn(*mut RawDiv) -> *mut u8;
   type DivChildDivFn = unsafe extern "C" fn(*mut RawDiv, *mut RawDiv, *mut RawDiv) -> *mut RawDiv;
   type DivIntoAnyFn = unsafe extern "C" fn(*mut RawAnyElement, *mut RawDiv) -> *mut RawAnyElement;
   type TextBlockFn =
      unsafe extern "C" fn(*mut RawDiv, *const SharedString, *const SharedString) -> *mut RawDiv;
   type SwitchNewFn = unsafe extern "C" fn(*mut RawSwitch, *const u8, usize, u8) -> *mut RawSwitch;
   type SwitchIntoDivFn = unsafe extern "C" fn(*mut RawDiv, *mut RawSwitch) -> *mut RawDiv;
   type AllocOrOomFn = unsafe extern "C" fn(usize, usize) -> *mut u8;

   struct Symbols {
      caller_loc: *const c_void,
      div_new: DivNewFn,
      div_flex: DivMutFn,
      div_flex_col: DivMutFn,
      div_style_mut: DivStyleMutFn,
      div_child_div: DivChildDivFn,
      div_into_any: DivIntoAnyFn,
      text_block: TextBlockFn,
      switch_new: SwitchNewFn,
      switch_into_div: SwitchIntoDivFn,
      alloc_or_oom: AllocOrOomFn,
      layout: SettingsLayout,
   }

   // SAFETY: function pointers and a static `Location` pointer in the target.
   unsafe impl Send for Symbols {}
   unsafe impl Sync for Symbols {}

   static SYMBOLS: OnceLock<Symbols> = OnceLock::new();

   pub fn locate(image: &Image<'static>) -> bool {
      let found = desktop::gpui(image).and_then(|gpui| {
         let layout = desktop::gpui_settings_layout(image, &gpui)?;
         Ok((gpui, layout))
      });
      let (gpui, layout) = match found {
         Ok(found) => found,
         Err(err) => {
            log::warn!("settings: {err}, leaving the page off");
            return false;
         },
      };
      // SAFETY: the builders were located by their cross-checked call order,
      // their layouts match `layout`, and these are their Rust ABI types.
      let symbols = unsafe {
         Symbols {
            caller_loc: gpui.caller_loc as *const c_void,
            div_new: std::mem::transmute::<usize, DivNewFn>(gpui.div_new),
            div_flex: std::mem::transmute::<usize, DivMutFn>(gpui.div_flex),
            div_flex_col: std::mem::transmute::<usize, DivMutFn>(gpui.div_flex_col),
            div_style_mut: std::mem::transmute::<usize, DivStyleMutFn>(gpui.div_style_mut),
            div_child_div: std::mem::transmute::<usize, DivChildDivFn>(gpui.div_child_div),
            div_into_any: std::mem::transmute::<usize, DivIntoAnyFn>(gpui.div_into_any),
            text_block: std::mem::transmute::<usize, TextBlockFn>(gpui.text_block),
            switch_new: std::mem::transmute::<usize, SwitchNewFn>(gpui.switch_new),
            switch_into_div: std::mem::transmute::<usize, SwitchIntoDivFn>(gpui.switch_into_div),
            alloc_or_oom: std::mem::transmute::<usize, AllocOrOomFn>(gpui.alloc_or_oom),
            layout,
         }
      };
      if SYMBOLS.set(symbols).is_err() {
         return true;
      }
      log::info!(
         "settings: resolved native GPUI builders (div={:#x}, switch={:#x}, text={:#x})",
         gpui.div_new,
         gpui.switch_new,
         gpui.text_block
      );
      true
   }

   struct Builder {
      sym: &'static Symbols,
   }

   impl Builder {
      fn raw_div(&self) -> RawDiv {
         let mut div = RawDiv::zeroed();
         // SAFETY: constructs an empty GPUI `Div` in a buffer that fits it.
         unsafe { (self.sym.div_new)(&raw mut div, self.sym.caller_loc) };
         div
      }

      fn chain(f: DivMutFn, mut div: RawDiv) -> RawDiv {
         let mut out = RawDiv::zeroed();
         // SAFETY: `f` moves `div` into `out`; both buffers fit a `Div`.
         unsafe { f(&raw mut out, &raw mut div) };
         out
      }

      fn style_div(&self, div: &mut RawDiv, f: impl FnOnce(&Style)) {
         // SAFETY: returns the live boxed `StyleRefinement` of this `Div`.
         let ptr = unsafe { (self.sym.div_style_mut)(&raw mut *div) };
         if !ptr.is_null() {
            f(&Style {
               ptr,
               at: &self.sym.layout.style,
            });
         }
      }

      fn v_stack(&self, gap: f32) -> RawDiv {
         let div = Self::chain(self.sym.div_flex, self.raw_div());
         let mut div = Self::chain(self.sym.div_flex_col, div);
         self.style_div(&mut div, |style| {
            style.lengths(&style.at.gap, gpui_px(gap));
         });
         div
      }

      fn text_block(&self, title: &str, subtitle: &str) -> RawDiv {
         let title = SharedString::from_str(title);
         let subtitle = SharedString::from_str(subtitle);
         let mut out = RawDiv::zeroed();
         // SAFETY: Mana's `TextBlock::new` takes both strings.
         unsafe { (self.sym.text_block)(&raw mut out, &raw const title, &raw const subtitle) };
         out
      }

      fn push_div(&self, mut parent: RawDiv, mut child: RawDiv) -> RawDiv {
         let mut out = RawDiv::zeroed();
         // SAFETY: moves both `Div`s into `div_child_div`.
         unsafe { (self.sym.div_child_div)(&raw mut out, &raw mut parent, &raw mut child) };
         out
      }

      fn switch_row(
         &self,
         id: &str,
         label: &str,
         description: &str,
         checked: bool,
         key: &'static str,
      ) -> RawDiv {
         let at = &self.sym.layout.switch;
         let id = intern(id);
         let mut switch = RawSwitch::zeroed();
         // SAFETY: creates a native Mana `Switch` in a buffer that fits it.
         unsafe {
            (self.sym.switch_new)(&raw mut switch, id.as_ptr(), id.len(), u8::from(checked));
         }
         // The defaults these overwrite own nothing.
         switch.put(at.label, SharedString::from_str(label));
         switch.put(at.description, SharedString::from_str(description));
         switch.put(at.on_change, self.alloc_action(key));
         switch.put(at.on_change + 8, &raw const SWITCH_FN_VTBL);
         let mut out = RawDiv::zeroed();
         // SAFETY: moves the `Switch` into its `Div`.
         unsafe { (self.sym.switch_into_div)(&raw mut out, &raw mut switch) };
         out
      }

      fn alloc_action(&self, key: &'static str) -> *mut RcInner {
         let id = register_action(key);
         // SAFETY: Discord's `alloc_or_oom`; its `Rc::drop` frees this layout.
         unsafe {
            let raw = (self.sym.alloc_or_oom)(align_of::<RcInner>(), size_of::<RcInner>());
            let inner = raw.cast::<RcInner>();
            inner.write(RcInner {
               strong: 1,
               weak: 1,
               action_id: id,
            });
            inner
         }
      }

      fn write_any(&self, mut div: RawDiv, sret: *mut RawAnyElement) {
         // SAFETY: writes the 32-byte `AnyElement` into the caller's sret.
         unsafe { (self.sym.div_into_any)(sret, &raw mut div) };
      }
   }

   struct Style {
      ptr: *mut u8,
      at: &'static desktop::StyleOffsets,
   }

   impl Style {
      fn put<T>(&self, field: usize, value: T) {
         if field + size_of::<T>() <= self.at.bytes {
            // SAFETY: the write stays inside the live `StyleRefinement`.
            unsafe {
               self
                  .ptr
                  .add(field)
                  .cast::<T>()
                  .write_unaligned(value);
            }
         }
      }

      fn length(&self, field: usize, value: u64) {
         self.put(field, value);
      }

      fn lengths(&self, fields: &[usize], value: u64) {
         for &field in fields {
            self.length(field, value);
         }
      }
   }

   /// `Some(AbsoluteLength::Pixels(px))` in GPUI's `StyleRefinement`.
   fn gpui_px(px: f32) -> u64 {
      u64::from(px.to_bits()) << 32
   }

   static ACTIONS: LazyLock<Mutex<Vec<&'static str>>> =
      LazyLock::new(|| Mutex::new(Vec::new()));

   fn register_action(key: &'static str) -> u64 {
      let mut actions = ACTIONS.lock().unwrap_or_else(PoisonError::into_inner);
      let id = actions.len() as u64;
      actions.push(key);
      id
   }

   fn lookup_action(id: u64) -> Option<&'static str> {
      let actions = ACTIONS.lock().unwrap_or_else(PoisonError::into_inner);
      usize::try_from(id)
         .ok()
         .and_then(|index| actions.get(index).copied())
   }

   /// Rust ABI, like the `Fn::call` slot it fills.
   unsafe fn switch_callback(
      self_ptr: *const u64,
      checked: u8,
      _window: *mut c_void,
      _app: *mut c_void,
   ) {
      if self_ptr.is_null() {
         return;
      }
      let _ = std::panic::catch_unwind(|| {
         // SAFETY: points to `RcInner.action_id`.
         let id = unsafe { *self_ptr };
         let Some(key) = lookup_action(id) else {
            return;
         };
         if !config::set_bool(key, checked != 0) {
            log::warn!("settings: could not write {key}");
         }
      });
   }

   struct Row {
      key: &'static str,
      label: &'static str,
      description: &'static str,
      value: fn(&config::Config) -> bool,
   }

   const ROWS: &[Row] = &[
      Row {
         key: "declutter.promoRows",
         label: "Promo rows",
         description: "Remove the Nitro, Shop, Quests and Family Center rows.",
         value: |config| config.declutter.promo_rows,
      },
      Row {
         key: "declutter.profileDecorations",
         label: "Profile decorations",
         description: "Hide avatar decorations, nameplates, effects and frames.",
         value: |config| config.declutter.profile_decorations,
      },
      Row {
         key: "declutter.serverTags",
         label: "Server tags",
         description: "Hide server and clan tags on users and profiles.",
         value: |config| config.declutter.server_tags,
      },
      Row {
         key: "declutter.staffTag",
         label: "Not Staff tag",
         description: "Best-effort hide; Discord draws it from the staff flag, so keep Experiments off.",
         value: |config| config.declutter.staff_tag,
      },
      Row {
         key: "declutter.composerButtons",
         label: "Composer gift and voice buttons",
         description: "Hide the gift and voice-message buttons in the message box.",
         value: |config| config.declutter.composer_buttons,
      },
      Row {
         key: "systemFont",
         label: "System font",
         description: "Draw text with the desktop font instead of gg sans.",
         value: |config| config.system_font,
      },
      Row {
         key: "declutter.quests",
         label: "Quests",
         description: "Remove quest payloads and surfaces.",
         value: |config| config.declutter.quests,
      },
      Row {
         key: "declutter.orbs",
         label: "Orbs",
         description: "Remove Orb balances and rewards.",
         value: |config| config.declutter.orbs,
      },
      Row {
         key: "declutter.promotions",
         label: "Promotions",
         description: "Remove promotion and upsell payloads.",
         value: |config| config.declutter.promotions,
      },
      Row {
         key: "declutter.shop",
         label: "Shop surfaces",
         description: "Empty the storefront, shop and billing surfaces.",
         value: |config| config.declutter.shop,
      },
      Row {
         key: "declutter.boostInfo",
         label: "Boost info",
         description: "Remove boost status and boost marketing.",
         value: |config| config.declutter.boost_info,
      },
      Row {
         key: "declutter.serverBoost",
         label: "Server boosts",
         description: "Hide the boost tab, rows and marketing surfaces.",
         value: |config| config.declutter.server_boost,
      },
      Row {
         key: "declutter.serverShop",
         label: "Server shop",
         description: "Hide the Guild Shop tab and its rows.",
         value: |config| config.declutter.server_shop,
      },
      Row {
         key: "notrack.disableAnalytics",
         label: "Block analytics",
         description: "Drop analytics, metrics, track and telemetry events.",
         value: |config| config.notrack.disable_analytics,
      },
      Row {
         key: "clearUrls",
         label: "Clean tracking parameters",
         description: "Strip common and host-scoped tracking parameters from links.",
         value: |config| config.clear_urls,
      },
      Row {
         key: "extras.toastNotifications",
         label: "Message notifications",
         description: "Show a desktop notification for new direct messages.",
         value: |config| config.extras.toast_notifications,
      },
      Row {
         key: "extras.toastFriendServers",
         label: "Friend server notifications",
         description: "Show a notification for a friend's message in a server.",
         value: |config| config.extras.toast_friend_servers,
      },
      Row {
         key: "silentTyping",
         label: "Hide typing indicator",
         description: "Stop sending typing events to other people.",
         value: |config| config.silent_typing,
      },
      Row {
         key: "hideCounts.friendRequests",
         label: "Hide friend request counts",
         description: "Keep incoming requests listed without their badge count.",
         value: |config| config.hide_counts.friend_requests,
      },
      Row {
         key: "hideCounts.messageRequests",
         label: "Hide message request counts",
         description: "Keep message requests listed without their badge count.",
         value: |config| config.hide_counts.message_requests,
      },
      Row {
         key: "fakenitro.streamQualityBypass",
         label: "Unlock stream quality",
         description: "Treat every Go Live resolution and frame rate as available.",
         value: |config| config.fakenitro.stream_quality_bypass,
      },
      Row {
         key: "experiments",
         label: "Experiments page",
         description: "Expose the Experiments page; this also draws a Not Staff tag in DMs.",
         value: |config| config.experiments,
      },
      Row {
         key: "visualHide",
         label: "Native paint layer",
         description: "Optional painted fallback; takes effect on the next launch.",
         value: |config| config.visual_hide,
      },
   ];

   pub fn render_page(sret: *mut RawAnyElement) -> bool {
      let Some(symbols) = SYMBOLS.get() else {
         return false;
      };
      ACTIONS
         .lock()
         .unwrap_or_else(PoisonError::into_inner)
         .clear();
      let config = config::get();
      let builder = Builder { sym: symbols };
      let mut root = builder.v_stack(10.0);
      root = builder.push_div(
         root,
         builder.text_block(
            "Sleepy",
            "Native filters and declutter. Changes save to quiet.json.",
         ),
      );
      for row in ROWS {
         root = builder.push_div(
            root,
            builder.switch_row(
               row.key,
               row.label,
               row.description,
               (row.value)(&config),
               row.key,
            ),
         );
      }
      builder.write_any(root, sret);
      true
   }
}

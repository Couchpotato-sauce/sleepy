//! A native **Sleepy** tab in Desktop Phoenix's User Settings.
//!
//! The page relabels page 24 (`Phoenix`), widens its visibility guard and
//! hooks `host::section`, so the page renders a small set of native Mana
//! switches. Each switch writes its key to `quiet.json`; the filters reload it
//! while Discord runs.
//!
//! The GPUI bindings resolve only `Div`, `TextBlock` and `Switch`; toggling a
//! switch calls [`config::set_bool`].

use std::{
   ffi::c_void,
   mem::size_of,
   ptr,
   sync::{
      LazyLock, Mutex, OnceLock, PoisonError,
      atomic::{AtomicUsize, Ordering},
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::desktop::{self, SettingsLayout, layout};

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
   let label = match crate::locs::settings_label_parts(image) {
      Ok(label) => label,
      Err(err) => {
         log::warn!("settings: {err}, leaving the sidebar label");
         return;
      },
   };
   match image.read(label.name, NEW_LABEL.len()) {
      Some(head) if head == b"Phoenix" => {},
      Some(_) => {
         log::warn!(
            "settings: the label at {:#x} is not Phoenix; skipping",
            label.name
         );
         return;
      },
      None => {
         log::warn!(
            "settings: the label at {:#x} is not readable; skipping",
            label.name
         );
         return;
      },
   }
   // SAFETY: exact-length `.rodata` string patch before Discord's threads run.
   match unsafe { image.write_code(label.name, NEW_LABEL) } {
      Ok(()) => log::info!("settings: relabeled page 24 to Sleepy"),
      Err(err) => log::warn!("settings: relabel failed: {err}"),
   }
}

fn patch_visibility(image: &Image<'static>) {
   let limit = match crate::locs::settings_visibility(image) {
      Ok(limit) => limit,
      Err(err) => {
         log::warn!("settings: {err}, leaving the page hidden");
         return;
      },
   };
   // `0x0f` -> `0x0e` excludes page 24 from the gated switch, so
   // `is_page_visible(24)` returns true.
   if image.read(limit, 1) != Some(&[0x0F][..]) {
      log::warn!("settings: the visibility guard at {limit:#x} moved; skipping");
      return;
   }
   // SAFETY: single-byte immediate in `.text`, written from the constructor.
   match unsafe { image.write_code(limit, &[0x0E]) } {
      Ok(()) => log::info!("settings: page 24 visibility unlocked"),
      Err(err) => log::warn!("settings: visibility patch failed: {err}"),
   }
}

fn hook_section(image: &Image<'static>) {
   let section = match crate::locs::settings_section(image) {
      Ok(section) => section,
      Err(err) => {
         log::warn!("settings: {err}, skipping the section hook");
         return;
      },
   };
   PAGE_OFFSET.store(section.page_offset, Ordering::Release);
   let pro = desktop::Prologues::of(phoenix_hook::x86::Abi::of(image)).frame;
   // SAFETY: runs from the constructor before Discord's threads; the detour
   // matches `host::section`'s six-argument sret ABI. The trampoline is
   // published before the entry is patched.
   let hooked = unsafe {
      image.hook_entry_with(
         section.func,
         pro.pattern,
         pro.len,
         section_detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, SectionFn>(trampoline);
            let _ = ORIGINAL.set(original);
         },
      )
   };
   if let Err(err) = hooked {
      log::warn!("settings: section hook failed: {err}");
      return;
   }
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
      unsafe {
         *host_state
            .cast::<u8>()
            .add(PAGE_OFFSET.load(Ordering::Acquire))
      }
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
      /// Every string this page shows is a literal in the loader, so the
      /// static variant owns nothing and needs no host allocator.
      const fn from_static(value: &'static str) -> Self {
         Self {
            tag: 0x18,
            _pad: [0; 7],
            ptr: value.as_ptr(),
            len: value.len(),
         }
      }
   }

   #[repr(C, align(16))]
   pub struct Scratch<const N: usize>([u8; N]);

   impl<const N: usize> Scratch<N> {
      const fn zeroed() -> Self {
         Self([0; N])
      }

      fn put<T>(&mut self, at: usize, value: T) {
         if at.checked_add(size_of::<T>()).is_some_and(|end| end <= N) {
            // SAFETY: in bounds of `self.0`, checked above.
            unsafe {
               self
                  .0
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
   // SAFETY: the vtable is immutable after construction and only holds
   // function pointers.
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

   // SAFETY: every field is a function pointer or a pointer to a static
   // `Location`; the struct is immutable after construction.
   unsafe impl Send for Symbols {}
   // SAFETY: all fields are immutable and the functions are reentrant.
   unsafe impl Sync for Symbols {}

   static SYMBOLS: OnceLock<Symbols> = OnceLock::new();

   pub fn locate(image: &Image<'static>) -> bool {
      let found = crate::locs::gpui(image).and_then(|gpui| {
         let layout = crate::locs::settings_layout(image, &gpui)?;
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

      fn text_block(&self, title: &'static str, subtitle: &'static str) -> RawDiv {
         let title = SharedString::from_static(title);
         let subtitle = SharedString::from_static(subtitle);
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
         id: &'static str,
         label: &'static str,
         description: &'static str,
         checked: bool,
         key: &'static str,
      ) -> RawDiv {
         let at = &self.sym.layout.switch;
         let mut switch = RawSwitch::zeroed();
         // SAFETY: creates a native Mana `Switch` in a buffer that fits it.
         unsafe {
            (self.sym.switch_new)(&raw mut switch, id.as_ptr(), id.len(), u8::from(checked));
         }
         // The defaults these overwrite own nothing.
         switch.put(at.label, SharedString::from_static(label));
         switch.put(at.description, SharedString::from_static(description));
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
         if field
            .checked_add(size_of::<T>())
            .is_some_and(|end| end <= self.at.bytes)
         {
            // SAFETY: the write stays inside the live `StyleRefinement`.
            unsafe {
               self.ptr.add(field).cast::<T>().write_unaligned(value);
            }
         }
      }

      fn lengths(&self, fields: &[usize], value: u64) {
         for &field in fields {
            self.put(field, value);
         }
      }
   }

   /// `Some(AbsoluteLength::Pixels(px))` in GPUI's `StyleRefinement`.
   fn gpui_px(px: f32) -> u64 {
      u64::from(px.to_bits()) << 32
   }

   static ACTIONS: LazyLock<Mutex<Vec<&'static str>>> = LazyLock::new(|| Mutex::new(Vec::new()));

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
         label: "Composer gift button",
         description: "Hide the gift button in the message box; takes effect on the next launch.",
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

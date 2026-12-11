//! A native **Sleepy** tab in Desktop Phoenix's User Settings.
//!
//! The page relabels page 25 (`Phoenix Dev`), widens its visibility guard and
//! hooks `host::section`, so the page renders a small set of native Mana
//! switches. Each switch writes its key to `quiet.json`; the filters reload it
//! while Discord runs.
//!
//! The GPUI bindings resolve only `Div`, `TextBlock` and `Switch`; toggling a
//! switch calls [`config::set_bool`].

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{
   ffi::c_void,
   mem::{MaybeUninit, size_of},
   sync::{
      OnceLock,
      atomic::{AtomicUsize, Ordering},
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::desktop::{self, SettingsLayout, layout};

use self::gpui::RawAnyElement;
use crate::config;

/// The settings page this build uses: 25 on 101441.
static PAGE: AtomicUsize = AtomicUsize::new(25);
/// The preview switch is a developer aid; read it once instead of on every
/// section render.
static PREVIEW: OnceLock<bool> = OnceLock::new();
/// The label is patched in place. The 101441 page is `Phoenix Dev`; the
/// seven-byte overwrite leaves the original ` Dev`, and the length store is
/// shortened to six so both the sidebar and the pane read `Sleepy`.
const NEW_LABEL: &[u8] = b"Sleepy ";

/// The 101441 section renderer takes `(sret, id, ctx)` and reads the page
/// from `*ctx`.
type SectionFnNew = unsafe extern "C" fn(
   sret: *mut RawAnyElement,
   id: *const c_void,
   ctx: *mut c_void,
) -> *mut RawAnyElement;

static ORIGINAL_NEW: OnceLock<SectionFnNew> = OnceLock::new();
static PAGE_OFFSET: AtomicUsize = AtomicUsize::new(0);

pub fn install(image: &Image<'static>) {
   PAGE.store(25, Ordering::Release);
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
   // The original label length (11 for `Phoenix Dev`) tells the page title
   // how many bytes to read. Shorten it with the name so the trailing ` Dev`
   // does not paint, and fall back to the spaced label if the store moved.
   let length = label
      .length
      .filter(|&at| image.read(at, 4) == Some(&11u32.to_le_bytes()));
   // SAFETY: exact-length `.rodata` string patch before Discord's threads run.
   match unsafe { image.write_code(label.name, NEW_LABEL) } {
      Ok(()) => {
         if let Some(at) = length {
            // SAFETY: the 4-byte label length beside the name load, checked
            // above and written from the constructor.
            match unsafe { image.write_code(at, &6u32.to_le_bytes()) } {
               Ok(()) => log::info!("settings: label length shortened to 6"),
               Err(err) => log::warn!("settings: label length patch failed: {err}"),
            }
         }
         log::info!("settings: relabeled the Phoenix page to Sleepy");
      },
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
   // Lowering the guard limit excludes the Sleepy page from the gated switch,
   // so `is_page_visible` returns true: 0x10 -> 0x0f on 101441.
   let (stock, patch) = (0x10_u8, 0x0F_u8);
   if image.read(limit, 1) != Some(&[stock][..]) {
      log::warn!("settings: the visibility guard at {limit:#x} moved; skipping");
      return;
   }
   // SAFETY: single-byte immediate in `.text`, written from the constructor.
   match unsafe { image.write_code(limit, &[patch]) } {
      Ok(()) => log::info!("settings: page visibility unlocked"),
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
   let pro = desktop::FRAME_PROLOGUE;
   // SAFETY: runs from the constructor before Discord's threads; the detour
   // matches the 101441 sret ABI. The trampoline is published before the
   // entry is patched.
   let hooked = unsafe {
      image.hook_entry_with(
         section.func,
         pro.pattern,
         pro.len,
         section_detour_new as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, SectionFnNew>(trampoline);
            let _ = ORIGINAL_NEW.set(original);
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

unsafe extern "C" fn section_detour_new(
   sret: *mut RawAnyElement,
   id: *const c_void,
   ctx: *mut c_void,
) -> *mut RawAnyElement {
   let page = catch_unwind(AssertUnwindSafe(|| {
      if ctx.is_null() {
         return u8::MAX;
      }
      // SAFETY: `ctx` is the live render context; its first word is the
      // state pointer the section reads the active page from.
      let state = unsafe { *ctx.cast::<*const u8>() };
      if state.is_null() {
         u8::MAX
      } else {
         // SAFETY: `state` is Discord's live HostState for this render.
         unsafe { *state.add(PAGE_OFFSET.load(Ordering::Acquire)) }
      }
   }))
   .unwrap_or(u8::MAX);
   let preview = *PREVIEW.get_or_init(|| std::env::var_os("SLEEPY_SETTINGS_PREVIEW").is_some());
   let rendered =
      if !sret.is_null() && (usize::from(page) == PAGE.load(Ordering::Acquire) || preview) {
         catch_unwind(AssertUnwindSafe(|| gpui::render_page(sret))).unwrap_or(false)
      } else {
         false
      };
   if rendered {
      return sret;
   }
   let Some(original) = ORIGINAL_NEW.get().copied() else {
      return sret;
   };
   // SAFETY: forwards all arguments verbatim to the original renderer.
   unsafe { original(sret, id, ctx) }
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
   // Host constructors can leave inactive fields and padding uninitialized.
   pub struct Scratch<const N: usize>(MaybeUninit<[u8; N]>);

   impl<const N: usize> Scratch<N> {
      const fn zeroed() -> Self {
         Self(MaybeUninit::zeroed())
      }

      fn put<T>(&mut self, at: usize, value: T) {
         if at.checked_add(size_of::<T>()).is_some_and(|end| end <= N) {
            // SAFETY: in bounds of `self.0`, checked above.
            unsafe {
               self
                  .0
                  .as_mut_ptr()
                  .cast::<u8>()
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
   pub struct RawAnyElement(MaybeUninit<[u8; layout::ANY_ELEMENT]>);

   #[repr(C)]
   struct RcInner {
      strong: usize,
      weak: usize,
      action_id: u64,
   }

   type ActionFn = unsafe fn(*const u64, u8, *mut c_void, *mut c_void);

   #[repr(C)]
   struct RcFnVtbl {
      drop_in_place: fn(*mut c_void),
      size: usize,
      align: usize,
      call_once: ActionFn,
      call_mut: ActionFn,
      call: ActionFn,
      extra: usize,
   }

   // The payload is a plain row index, so dropping it has no effect.
   fn drop_action(_: *mut c_void) {}

   static SWITCH_FN_VTBL: RcFnVtbl = RcFnVtbl {
      drop_in_place: drop_action,
      size: size_of::<u64>(),
      align: align_of::<u64>(),
      call_once: switch_callback,
      call_mut: switch_callback,
      call: switch_callback,
      extra: 0,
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
      caller_loc: usize,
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
            caller_loc: gpui.caller_loc,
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
         unsafe { (self.sym.div_new)(&raw mut div, self.sym.caller_loc as *const c_void) };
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
         index: usize,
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
         switch.put(at.on_change, self.alloc_action(index));
         switch.put(at.on_change + 8, &raw const SWITCH_FN_VTBL);
         let mut out = RawDiv::zeroed();
         // SAFETY: moves the `Switch` into its `Div`.
         unsafe { (self.sym.switch_into_div)(&raw mut out, &raw mut switch) };
         out
      }

      fn alloc_action(&self, index: usize) -> *mut RcInner {
         // SAFETY: Discord's `alloc_or_oom`; its `Rc::drop` frees this layout.
         unsafe {
            let raw = (self.sym.alloc_or_oom)(size_of::<RcInner>(), align_of::<RcInner>());
            if raw.is_null() {
               log::warn!("settings: alloc_or_oom returned null");
               std::process::abort();
            }
            let inner = raw.cast::<RcInner>();
            inner.write(RcInner {
               strong: 1,
               weak: 1,
               action_id: index as u64,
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
         let Some(row) = usize::try_from(id).ok().and_then(|index| ROWS.get(index)) else {
            return;
         };
         if !config::set_bool(row.key, checked != 0) {
            log::warn!("settings: could not write {}", row.key);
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
         description: "Hide avatar decorations, banners, nameplates, effects and frames; startup patches take effect on the next launch.",
         value: |config| config.declutter.profile_decorations,
      },
      Row {
         key: "declutter.profileDividers",
         label: "Profile dividers",
         description: "Hide the profile popout's section dividers and spacers.",
         value: |config| config.declutter.profile_dividers,
      },
      Row {
         key: "declutter.serverTags",
         label: "Server tags",
         description: "Hide server and clan tags on users and profiles; takes effect on the next launch.",
         value: |config| config.declutter.hide_server_tags(),
      },
      Row {
         key: "declutter.staffTag",
         label: "Not Staff tag",
         description: "Hide the Not Staff label when the client draws it.",
         value: |config| config.declutter.staff_tag,
      },
      Row {
         key: "declutter.composerButtons",
         label: "Composer buttons",
         description: "Hide the gift and voice-message buttons; the gift button change applies on the next launch.",
         value: |config| config.declutter.composer_buttons,
      },
      Row {
         key: "systemFont",
         label: "System font",
         description: "Draw Discord's text with the desktop font.",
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
         description: "Hide the boost tab, rows and marketing surfaces. Takes effect on the next launch.",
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
         key: "fakenitro.streamQualityBypass",
         label: "Unlock stream quality",
         description: "Treat every Go Live resolution and frame rate as available. Takes effect on the next launch.",
         value: |config| config.fakenitro.stream_quality_bypass,
      },
   ];

   pub fn render_page(sret: *mut RawAnyElement) -> bool {
      let Some(symbols) = SYMBOLS.get() else {
         return false;
      };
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
      for (index, row) in ROWS.iter().enumerate() {
         root = builder.push_div(
            root,
            builder.switch_row(
               row.key,
               row.label,
               row.description,
               (row.value)(&config),
               index,
            ),
         );
      }
      builder.write_any(root, sret);
      true
   }
}

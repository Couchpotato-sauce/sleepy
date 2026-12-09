//! Keeps the joined voice channel in its category on Phoenix 2.0.101081.
//!
//! The native channel-list producer appends every channel to the ordinary
//! snapshot vector, then appends a second, hoisted copy to a candidate vector
//! when the channel is selected/active or when it matches the joined voice
//! channel. The hoisted vector drives the pinned section above the category,
//! so the row moves when you join and the list reflows when other people
//! join or leave active voice channels.
//!
//! Three admissions reach the same `Vec::push`:
//!
//! ```text
//! 0x158885a1  jne  push        ; the paired selected/active flag is set
//! 0x158885b6  je   joined      ; the active-channel set missed; else push
//! 0x158885ff  je   push        ; the joined channel id matches
//! ```
//!
//! Every channel is already in the ordinary vector, so skipping only the
//! hoisted appends leaves each channel once, in category order. The ordinary
//! predicate and the channel records are untouched.
//!
//! The channel-list emitter marks the active/joined row with the snapshot
//! byte `+0xcb`; forcing that read to zero in the emitter keeps the row on
//! the ordinary path. The scheduled reveal (`"channel-list-scroll"`) is
//! disabled too, so a voice-state update cannot seek the viewport.
//!
//! Set `SLEEPY_NO_VOICE_PIN=1` to keep the stock jumps, emitter and reveal.

use phoenix_hook::image::Image;

/// The paired selected/active flag branch, `jne push`.
const SITE_FLAG: usize = 0x1588_85a1;
/// The active-channel set branch, `je` to the joined check.
const SITE_ACTIVE: usize = 0x1588_85b6;
/// The joined-channel id branch, `je push`.
const SITE_JOINED: usize = 0x1588_85ff;
/// Virtual address of the enclosing channel-list producer entry.
const FUNCTION: usize = 0x1588_79bb;
/// The channel-list emitter, which owns the `+0xcb` active-row read.
const EMITTER: usize = 0x0d50_f440;
/// The scheduled-reveal function and its seek call.
const REVEAL: usize = 0x0d5a_bfbf;
/// The secondary reveal registration function.
const REVEAL_B: usize = 0x0d5a_d22c;

/// `cmp byte ptr [rsp+0x4a8], 0; jne push`.
const STOCK_FLAG: [u8; 10] = [
   0x80, 0xbc, 0x24, 0xa8, 0x04, 0x00, 0x00, 0x00, 0x75, 0x15,
];
/// `test al, al; je ordinary`.
const STOCK_ACTIVE: [u8; 4] = [0x84, 0xc0, 0x74, 0x2f];
/// `mov rax, [rsp+0x4a0]; cmp rax, [r14+0x58]; je push`.
const STOCK_JOINED: [u8; 14] = [
   0x48, 0x8b, 0x84, 0x24, 0xa0, 0x04, 0x00, 0x00, 0x49, 0x3b, 0x46, 0x58, 0x74, 0xb7,
];

/// Fall through to the active-set check instead of the hoisted push.
const PATCH_FLAG: [u8; 2] = [0x90, 0x90];
/// Skip the active-set push; the joined check below then falls through.
const PATCH_ACTIVE: [u8; 2] = [0xeb, 0x2f];
/// Fall through to the ordinary-path jump instead of the hoisted push.
const PATCH_JOINED: [u8; 2] = [0x90, 0x90];

/// `mov r15b, [r14+0xcb]`: the active/joined row marker.
const STOCK_CB: [u8; 7] = [0x45, 0x8a, 0xbe, 0xcb, 0x00, 0x00, 0x00];
/// `xor r15d, r15d` plus four NOPs: read the marker as zero.
const PATCH_CB: [u8; 7] = [0x45, 0x31, 0xff, 0x90, 0x90, 0x90, 0x90];
/// `call *[rip+disp]` scheduling the `channel-list-scroll` seek.
const STOCK_REVEAL: [u8; 6] = [0xff, 0x15, 0xa5, 0xa3, 0x19, 0x0b];
/// No seek.
const PATCH_REVEAL: [u8; 6] = [0x90; 6];
/// `je` to the reveal null-result cleanup.
const STOCK_REVEAL_B: [u8; 2] = [0x74, 0x46];
/// Always take that cleanup path.
const PATCH_REVEAL_B: [u8; 2] = [0xeb, 0x46];


/// Installs the hoist patch when the exact producer shape is present.
pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_VOICE_PIN").is_some() {
      return;
   }
   if !phoenix_sigs::desktop::is_101081(image) {
      return;
   }
   let Some(base) = image.segments.iter().map(|segment| segment.addr).min() else {
      log::warn!("voice pin: no image base; leaving the stock jumps");
      return;
   };
   let sites = [
      (SITE_FLAG, &STOCK_FLAG[..], &PATCH_FLAG[..], 8, FUNCTION),
      (SITE_ACTIVE, &STOCK_ACTIVE[..], &PATCH_ACTIVE[..], 2, FUNCTION),
      (SITE_JOINED, &STOCK_JOINED[..], &PATCH_JOINED[..], 12, FUNCTION),
      (0x0d50_f864, &STOCK_CB[..], &PATCH_CB[..], 0, EMITTER),
      (0x0d5a_c1f5, &STOCK_REVEAL[..], &PATCH_REVEAL[..], 0, REVEAL),
      (0x0d5a_d293, &STOCK_REVEAL_B[..], &PATCH_REVEAL_B[..], 0, REVEAL_B),
   ];
   let mut writes = Vec::with_capacity(sites.len());
   for &(rva, stock, patch, context, function) in &sites {
      let (Some(site), Some(context_start), Some(expected)) = (
         base.checked_add(rva),
         base.checked_add(rva - context),
         base.checked_add(function),
      ) else {
         log::warn!("voice pin: site address overflowed; leaving the stock code");
         return;
      };
      let bounds = image.function_bounds(site);
      if bounds.map(|(start, _)| start) != Some(expected) {
         log::warn!("voice pin: function bounds {bounds:?} changed; leaving the stock code");
         return;
      }
      if !image.is_code(site) || image.read(context_start, stock.len()) != Some(stock) {
         log::warn!("voice pin: bytes changed @ {site:#x}; leaving the stock code");
         return;
      }
      writes.push((site, patch));
   }
   // SAFETY: the exact build, enclosing function, code mappings and
   // surrounding bytes are checked above. The two-byte writes keep
   // instruction lengths and run in the constructor before Discord starts
   // its threads.
   match unsafe { image.write_code_batch(&writes) } {
      Ok(()) => log::info!("voice pin: hoisted rows, emitter marker and reveal disabled"),
      Err(err) => log::warn!("voice pin: {err}"),
   }
}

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
//! Set `SLEEPY_NO_VOICE_PIN=1` to keep the stock jumps.

use phoenix_hook::image::Image;

/// The paired selected/active flag branch, `jne push`.
const SITE_FLAG: usize = 0x1588_85a1;
/// The active-channel set branch, `je` to the joined check.
const SITE_ACTIVE: usize = 0x1588_85b6;
/// The joined-channel id branch, `je push`.
const SITE_JOINED: usize = 0x1588_85ff;
/// Virtual address of the enclosing channel-list producer entry.
const FUNCTION: usize = 0x1588_79bb;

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
   let Some(function) = base.checked_add(FUNCTION) else {
      log::warn!("voice pin: producer address overflowed; leaving the stock jumps");
      return;
   };
   let sites = [
      (SITE_FLAG, &STOCK_FLAG[..], &PATCH_FLAG[..], 8),
      (SITE_ACTIVE, &STOCK_ACTIVE[..], &PATCH_ACTIVE[..], 2),
      (SITE_JOINED, &STOCK_JOINED[..], &PATCH_JOINED[..], 12),
   ];
   let mut writes = Vec::with_capacity(sites.len());
   for &(rva, stock, patch, context) in &sites {
      let (Some(site), Some(context_start)) =
         (base.checked_add(rva), base.checked_add(rva - context))
      else {
         log::warn!("voice pin: branch address overflowed; leaving the stock jumps");
         return;
      };
      let bounds = image.function_bounds(site);
      if bounds.map(|(start, _)| start) != Some(function) {
         log::warn!("voice pin: producer bounds {bounds:?} changed; leaving the stock jumps");
         return;
      }
      if !image.is_code(site) || image.read(context_start, stock.len()) != Some(stock) {
         log::warn!("voice pin: branch bytes changed @ {site:#x}; leaving the stock jumps");
         return;
      }
      writes.push((site, patch));
   }
   // SAFETY: the exact build, enclosing function, code mappings and surrounding
   // bytes are checked above. The two-byte writes keep instruction lengths and
   // run in the constructor before Discord starts its threads.
   match unsafe { image.write_code_batch(&writes) } {
      Ok(()) => log::info!("voice pin: hoisted voice rows disabled @ 3 branches"),
      Err(err) => log::warn!("voice pin: {err}"),
   }
}

//! Phoenix's pending friend and message request counts, hidden while the
//! requests themselves stay listed.
//!
//! The friend requests count is answered with 0 where Phoenix computes it, for
//! the DM list's Friends row and the inbox's Friends tab, and taken out of the
//! Home button's count and the badge built like it. The message requests count
//! also decides whether the Message Requests row shows, so only its DM badge
//! draws 0. The switches live under `hideCounts` in `quiet.json`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
   OnceLock,
   atomic::{AtomicUsize, Ordering},
};

use phoenix_hook::image::Image;
use phoenix_sigs::{
   Found,
   desktop::{FRIENDS_BADGE, HookPoint, MESSAGE_REQUESTS_BADGE},
};

use crate::{config, locs};

/// The DM list's row badge, `fn(out, id: &str, count: u32, _, _) -> out`.
type BadgeFn = unsafe extern "C" fn(*mut u8, *const u8, usize, u32, usize, usize) -> *mut u8;
/// `u32 f(&RelationshipStore)`.
type CountFn = unsafe extern "C" fn(*const u8) -> u32;

/// `fn(out: &mut [u64; N], &RelationshipStore) -> out`. Both the legacy
/// 8-word tally and 2498's 5-word tally use only words 1 and 2 in the detour.
type TallyFn = unsafe extern "C" fn(*mut u64, *const u8) -> *mut u64;
/// The tally's incoming friend requests, which badge the Pending tab.
const TALLY_INCOMING: usize = 1;
/// The tally's count after them, which its readers only add to the others.
const TALLY_SUMMED: usize = 2;

/// The Home badge's state when it shows a count.
const STATE_COUNT: u32 = 2;
/// The Home badge's state when it shows nothing.
const STATE_NONE: u32 = 0;

/// Linux builds draw each DM badge through its own copy of the badge.
const BADGES: usize = 2;
const BADGE_SLOTS: [&str; BADGES] = ["count_slots:dm_friends", "count_slots:dm_requests"];
static BADGE: [OnceLock<BadgeFn>; BADGES] = [const { OnceLock::new() }; BADGES];
const BADGE_DETOURS: [BadgeFn; BADGES] = [badge::<0>, badge::<1>];
static FRIEND_REQUESTS: OnceLock<CountFn> = OnceLock::new();
static HOME_COUNT: OnceLock<CountFn> = OnceLock::new();
static TALLY: OnceLock<TallyFn> = OnceLock::new();
/// The Home badge's trampoline, which [`home_badge_shim`] calls.
static HOME_BADGE: AtomicUsize = AtomicUsize::new(0);

/// Hooks what draws and computes the counts from [`crate::prepare`], before
/// Discord's threads run.
pub fn install(image: &Image<'static>) {
   let found = match crate::locs::pending_counts(image) {
      Ok(found) => found,
      Err(err) => {
         log::warn!("pending counts: {err}, the counts stay");
         return;
      },
   };
   // On 2498 the Home selectors, including the memoized badge builder, call
   // the shared count. It is already filtered there, before the badge picks
   // its count or unread-dot state; subtracting again would hide other counts.
   #[cfg(feature = "phoenix-2498")]
   let adjust_home = !phoenix_sigs::desktop::is_2498(image);
   #[cfg(not(feature = "phoenix-2498"))]
   let adjust_home = true;
   // The legacy locators read the friend requests count's unpatched code.
   let home = adjust_home.then(|| {
      (
         locs::home_count(image, found.friend_requests),
         locs::home_badge(image, found.friend_requests),
      )
   });

   for (index, &func) in found.badges.iter().take(BADGES).enumerate() {
      // SAFETY: runs before Discord's threads, and the detour has the badge's
      // ABI. The trampoline is published before the entry is patched.
      unsafe {
         hook(
            image,
            Ok(func),
            BADGE_SLOTS[index],
            BADGE_DETOURS[index] as usize,
            |original| {
               // SAFETY: the trampoline replays the displaced instructions and
               // continues in the badge.
               let _ = BADGE[index].set(std::mem::transmute::<usize, BadgeFn>(original));
            },
         );
      }
   }
   // SAFETY: as above, for the count's ABI.
   unsafe {
      hook(
         image,
         Ok(found.friend_requests),
         "count_slots:friend_requests",
         friend_requests as *const () as usize,
         |original| {
            // SAFETY: continuing in the count.
            let _ = FRIEND_REQUESTS.set(std::mem::transmute::<usize, CountFn>(original));
         },
      );
   }
   if let Some((home, home_state)) = home {
      // SAFETY: as above, for the count's ABI and the shim which keeps the
      // Home badge's registers.
      unsafe {
         hook(
            image,
            home,
            "count_slots:home",
            home_count as *const () as usize,
            |original| {
               // SAFETY: continuing in the Home button's count.
               let _ = HOME_COUNT.set(std::mem::transmute::<usize, CountFn>(original));
            },
         );
         hook(
            image,
            home_state,
            "count_slots:home_badge",
            home_badge_shim as *const () as usize,
            |original| HOME_BADGE.store(original, Ordering::Release),
         );
      }
   }
   // SAFETY: as above, for the tally's ABI.
   unsafe {
      hook(
         image,
         locs::relationship_counts(image),
         "count_slots:relationships",
         tally as *const () as usize,
         |original| {
            // SAFETY: continuing in the tally.
            let _ = TALLY.set(std::mem::transmute::<usize, TallyFn>(original));
         },
      );
   }
}

/// Sends `func` to `detour` and publishes what runs the original before the
/// detour can run.
///
/// # Safety
///
/// As for [`Image::hook_entry_with`] and [`Image::swap_words`].
unsafe fn hook<F: FnOnce(usize)>(
   image: &Image<'static>,
   func: Found<usize>,
   slot_key: &'static str,
   detour: usize,
   publish: F,
) -> bool {
   let hooked = func.and_then(|func| {
      let hooked = match locs::count_hook_point(image, slot_key, func)? {
         // SAFETY: forwarded from the caller.
         HookPoint::Entry(prologue) => {
            // SAFETY: forwarded from the caller; the prologue was located in
            // this image, and `publish` runs before the entry is patched.
            unsafe { image.hook_entry_with(func, prologue.pattern, prologue.len, detour, publish) }
         },
         HookPoint::Slots(slots) => {
            let mut writes = Vec::with_capacity(slots.len());
            for slot in slots {
               writes.push((slot.address, detour));
            }
            publish(func);
            // SAFETY: count_hook_point validated every aligned pointer and its
            // referencing displacement. The caller provides the detour's ABI.
            unsafe { image.swap_words(&writes) }.map(|_| func)
         },
      };
      hooked
         .map(|original| (func, original))
         .map_err(|err| format!("{func:#x}: {err}"))
   });
   match hooked {
      Ok((func, _)) => {
         log::info!("pending counts: hooked @ {func:#x}");
         true
      },
      Err(err) => {
         log::warn!("pending counts: {err}");
         false
      },
   }
}

extern "C" fn badge<const N: usize>(
   out: *mut u8,
   id: *const u8,
   id_len: usize,
   count: u32,
   cx: usize,
   window: usize,
) -> *mut u8 {
   // The jump is written just before `BADGE` is set, all before Discord runs.
   let original = *BADGE[N].wait();
   let hidden = catch_unwind(AssertUnwindSafe(|| {
      if id.is_null() || id_len == 0 || id_len >= 64 {
         false
      } else {
         // SAFETY: Phoenix passes the id as a live `&str`; the cap keeps a
         // corrupt length from becoming an unbounded slice.
         let id_bytes = unsafe { std::slice::from_raw_parts(id, id_len) };
         let flags = config::flags();
         id_bytes == FRIENDS_BADGE && flags.hide_friend_requests
            || id_bytes == MESSAGE_REQUESTS_BADGE && flags.hide_message_requests
      }
   }))
   .unwrap_or(false);
   let count = if hidden { 0 } else { count };
   // SAFETY: the trampoline runs the original with Phoenix's arguments.
   unsafe { original(out, id, id_len, count, cx, window) }
}

extern "C" fn friend_requests(store: *const u8) -> u32 {
   let hide = catch_unwind(AssertUnwindSafe(|| {
      config::flags().hide_friend_requests
   }))
   .unwrap_or(false);
   if hide {
      return 0;
   }
   let original = *FRIEND_REQUESTS.wait();
   // SAFETY: the trampoline runs the original with Phoenix's argument.
   unsafe { original(store) }
}

extern "C" fn home_count(store: *const u8) -> u32 {
   // SAFETY: the trampoline runs the original with Phoenix's argument.
   let count = unsafe { (*HOME_COUNT.wait())(store) };
   catch_unwind(AssertUnwindSafe(|| without_friend_requests(store, count))).unwrap_or(count)
}

extern "C" fn tally(out: *mut u64, store: *const u8) -> *mut u64 {
   // SAFETY: the trampoline runs the original with Phoenix's arguments.
   let returned = unsafe { (*TALLY.wait())(out, store) };
   let _ = catch_unwind(AssertUnwindSafe(|| {
      if returned == out && !out.is_null() && config::flags().hide_friend_requests {
         // SAFETY: the located tally fills words 1 and 2 in its return slot
         // on both layouts. The detour never touches the rest of the tally.
         unsafe {
            *out.add(TALLY_SUMMED) =
               (*out.add(TALLY_SUMMED)).saturating_add(*out.add(TALLY_INCOMING));
            *out.add(TALLY_INCOMING) = 0;
         }
      }
   }));
   returned
}

/// `count` less the friend requests while they are hidden.
fn without_friend_requests(store: *const u8, count: u32) -> u32 {
   match FRIEND_REQUESTS.get() {
      Some(requests) if config::flags().hide_friend_requests => {
         // SAFETY: Phoenix passed the store the count came from.
         count.saturating_sub(unsafe { requests(store) })
      },
      _ => count,
   }
}

/// Takes the friend requests out of the Home badge the original returned and
/// answers it as `state | count << 32`.
extern "C" fn home_badge(store: *const u8, state: u32, count: u32) -> u64 {
   let (state, count) = if state == STATE_COUNT {
      let count = catch_unwind(AssertUnwindSafe(|| without_friend_requests(store, count)))
         .unwrap_or(count);
      // Phoenix looks for unread DMs only when it counts nothing, so a dot
      // they would show is lost when only friend requests were counted.
      (if count == 0 { STATE_NONE } else { STATE_COUNT }, count)
   } else {
      (state, count)
   };
   u64::from(state) | u64::from(count) << 32
}

/// [`home_badge_shim`] for the System V ABI, which passes the count in `edx`
/// already.
///
/// # Safety
///
/// This replaces the same host function.
#[unsafe(naked)]
unsafe extern "C" fn home_badge_shim() {
   core::arch::naked_asm!(
      "push rbx",
      "mov rbx, rdi",
      "call qword ptr [rip + {original}]",
      "mov rdi, rbx",
      "mov esi, eax",
      "call {adjust}",
      "mov rdx, rax",
      "shr rdx, 32",
      "pop rbx",
      "ret",
      original = sym HOME_BADGE,
      adjust = sym home_badge,
   );
}

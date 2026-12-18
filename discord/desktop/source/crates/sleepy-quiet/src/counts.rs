//! Phoenix's pending friend and message request counts, hidden while the
//! requests themselves stay listed.
//!
//! The friend requests count is answered with 0 where Phoenix computes it, for
//! the DM list's Friends row and the inbox's Friends tab, and taken out of the
//! Home button's count and the badge built like it. The switch lives under
//! `hideCounts` in `quiet.json`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use phoenix_hook::image::Image;
use phoenix_sigs::{Found, desktop::HookPoint};

use crate::{config, locs};

/// `u32 f(&RelationshipStore)`.
type CountFn = unsafe extern "C" fn(*const u8) -> u32;

/// `fn(out: &mut [u64; N], &RelationshipStore) -> out`. The detour reads
/// only the incoming-request word and the count after it.
type TallyFn = unsafe extern "C" fn(*mut u64, *const u8) -> *mut u64;
/// The tally's incoming friend requests, which badge the Pending tab.
const TALLY_INCOMING: usize = 1;
/// The tally's count after them, which its readers only add to the others.
const TALLY_SUMMED: usize = 2;

static FRIEND_REQUESTS: OnceLock<CountFn> = OnceLock::new();
static TALLY: OnceLock<TallyFn> = OnceLock::new();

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

extern "C" fn friend_requests(store: *const u8) -> u32 {
   let hide =
      catch_unwind(AssertUnwindSafe(|| config::flags().hide_friend_requests)).unwrap_or(false);
   if hide {
      return 0;
   }
   let original = *FRIEND_REQUESTS.wait();
   // SAFETY: the trampoline runs the original with Phoenix's argument.
   unsafe { original(store) }
}

extern "C" fn tally(out: *mut u64, store: *const u8) -> *mut u64 {
   // SAFETY: the trampoline runs the original with Phoenix's arguments.
   let returned = unsafe { (*TALLY.wait())(out, store) };
   let _ = catch_unwind(AssertUnwindSafe(|| {
      if returned == out
         && !out.is_null()
         && out.is_aligned()
         && config::flags().hide_friend_requests
      {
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

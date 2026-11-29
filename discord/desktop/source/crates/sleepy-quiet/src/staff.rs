//! Sets the staff flag only so Discord exposes its Experiments page.
//!
//! There is no separate staff toggle; the experiments setting owns bit 0 of
//! `flag_override`.

use std::{
   ffi::c_void,
   ptr,
   sync::{
      OnceLock,
      atomic::{AtomicBool, Ordering},
   },
};

use phoenix_hook::image::Image;
use phoenix_sigs::StaffField as Field;

const STAFF: u64 = 1;

static LOCATED: OnceLock<Option<Field>> = OnceLock::new();
static SET: AtomicBool = AtomicBool::new(false);

pub fn prepare(image: &Image<'static>) {
   LOCATED.get_or_init(|| {
      crate::locs::staff(image)
         .inspect_err(|err| log::warn!("experiments: {err}, leaving the flag alone"))
         .ok()
   });
}

/// # Safety
///
/// `state` is the live `&StoreState` a gateway handler received.
pub unsafe fn apply(state: *mut c_void) {
   let Some(Some(field)) = LOCATED.get() else {
      return;
   };
   if state.is_null() {
      return;
   }
   let on = crate::config::flags().experiments;
   if !on && !SET.load(Ordering::Acquire) {
      return;
   }
   // SAFETY: the flag read loads `tag` as `u32` (`1` == `Some`) and `value` as
   // `u64` from `&StoreState`, which every gateway handler receives first.
   unsafe {
      let tag = state.byte_add(field.tag).cast::<u32>();
      let value = state.byte_add(field.value).cast::<u64>();
      let had = ptr::read(tag) == 1;
      let current = if had { ptr::read(value) } else { 0 };
      let wanted = if on {
         current | STAFF
      } else {
         current & !STAFF
      };
      if wanted == current {
         return;
      }
      if wanted == 0 {
         // Clear the tag first so a concurrent reader never sees Some(0).
         ptr::write(tag, 0);
         ptr::write(value, 0);
      } else {
         ptr::write(value, wanted);
         ptr::write(tag, 1);
      }
   }
   if on {
      if !SET.swap(true, Ordering::AcqRel) {
         log::info!("experiments: staff flag set");
      }
   } else {
      SET.store(false, Ordering::Release);
      log::info!("experiments: staff flag cleared");
   }
}

//! `FakeNitro`'s native Go Live quality bypass.
//!
//! Phoenix's `meetsApplicationStreamRequirements(&User, has_guild, guild_tier,
//! preset, resolution, fps)` decides whether the account may use a stream
//! preset. The function starts with a branch, so there is no relocatable
//! prologue to trampoline through; the entry is replaced with a jump to a
//! detour that answers yes. Turning the setting off takes effect on the next
//! launch, like the visual hide.

use phoenix_hook::image::Image;

use crate::config;

pub fn install(image: &Image<'static>) {
   if !config::get().fakenitro.stream_quality_bypass {
      return;
   }
   let func = match crate::locs::stream_quality(image) {
      Ok(func) if image.is_code(func) => func,
      Ok(func) => {
         log::warn!("stream quality: @ {func:#x} is not code; leaving it locked");
         return;
      },
      Err(err) => {
         log::info!("stream quality: {err}, Nitro tiers stay locked");
         return;
      },
   };
   // `jmp qword ptr [rip+0]` followed by the absolute detour address.
   let mut jump = [0u8; 14];
   jump[0] = 0xFF;
   jump[1] = 0x25;
   jump[6..].copy_from_slice(&(can_stream as *const () as usize).to_le_bytes());
   // The whole entry is overwritten, so the function must start here and be
   // at least as long as the jump. A `ret` inside the displaced bytes is
   // checked separately for images without unwind bounds.
   let Some((start, end)) = image.function_bounds(func) else {
      log::warn!("stream quality: @ {func:#x} has no function bounds");
      return;
   };
   if start != func || end.saturating_sub(func) < jump.len() {
      log::warn!("stream quality: @ {func:#x} is shorter than the entry jump");
      return;
   }
   match image.read(func, jump.len()) {
      Some(head) if head.len() == jump.len() && !head.contains(&0xC3) => {},
      Some(_) => {
         log::warn!("stream quality: @ {func:#x} is shorter than the entry jump");
         return;
      },
      None => {
         log::warn!("stream quality: cannot read @ {func:#x}");
         return;
      },
   }
   // SAFETY: runs during the constructor, before Discord's threads can call
   // this leaf, and the detour has the check's SysV argument ABI.
   match unsafe { image.write_code(func, &jump) } {
      Ok(()) => log::info!("stream quality: unlocked @ {func:#x}"),
      Err(err) => log::warn!("stream quality: {err}"),
   }
}

const extern "C" fn can_stream(
   _user: *const u8,
   _has_guild: u8,
   _guild_tier: u8,
   _preset: u8,
   _resolution: u32,
   _fps: u32,
) -> u8 {
   1
}

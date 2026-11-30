//! Verified no-badge branches for Linux Phoenix 0.1.0.2334.
//!
//! This is a deliberate fixed-address table for one build, not a general
//! locator. The build ID and the per-site byte checks fail closed; a new
//! build needs a new table or a discovered signature.

use phoenix_hook::image::{BuildId, Image};

use crate::Found;

const BUILD_2334: [u8; 20] = [
   0xcb, 0xe4, 0xba, 0x16, 0xfb, 0xcb, 0x47, 0xd4, 0x65, 0x3b, 0x5a, 0x66, 0x6f, 0x7d, 0xd6, 0xf6,
   0x5b, 0xcb, 0xb8, 0x25,
];

/// The verified opcode prefix that makes a tag row take its no-badge branch.
#[derive(Clone, Copy, Debug)]
pub struct TagBadgeSkip {
   pub surface: &'static str,
   pub at: usize,
   pub patch: &'static [u8],
}

struct Site {
   surface: &'static str,
   function: usize,
   branch: usize,
   check: &'static [u8],
   destination: usize,
   no_badge: &'static [u8],
}

const FRIENDS: Site = Site {
   surface: "Friends",
   function: 0x0bb9_3cae,
   branch: 0x0bb9_5c46,
   // cmp qword [rax+0x540], -1; je .no_badge
   check: &[0x48, 0x83, 0xb8, 0x40, 0x05, 0x00, 0x00, 0xff],
   destination: 0x0bb9_5cdb,
   // Copy the existing 0x68-byte row label without attaching a badge.
   no_badge: &[
      0x6a, 0x68, 0x59, 0x48, 0x8d, 0xbc, 0x24, 0xd0, 0x00, 0x00, 0x00, 0x48, 0x8d, 0xb4, 0x24,
      0xe0, 0x01, 0x00, 0x00, 0xf3, 0xa4,
   ],
};

const DIRECT_MESSAGES: Site = Site {
   surface: "Direct Messages",
   function: 0x0a81_b0fd,
   branch: 0x0a81_e1cd,
   // cmp qword [rbx], -1; je .no_badge
   check: &[0x48, 0x83, 0x3b, 0xff],
   destination: 0x0a81_e21d,
   // Set the optional child to null and jump to the standard row assembly.
   no_badge: &[0x45, 0x31, 0xf6, 0xe9, 0xa4, 0x03, 0x00, 0x00],
};

// The two `GuildTagList` builders append one `ClanTag` per tag. Their empty
// input path writes the existing output length and returns, so taking it
// leaves the name, avatar and status in place without any tag element.
const TAG_LIST: Site = Site {
   surface: "Tag list",
   function: 0x0a54_bed8,
   branch: 0x0a54_befa,
   // cmp rbx, rax; je .empty
   check: &[0x48, 0x39, 0xc3],
   destination: 0x0a54_c0a1,
   // mov qword [rcx], r8; add rsp, 748h
   no_badge: &[0x4c, 0x89, 0x01],
};

const TAG_LIST_DETAIL: Site = Site {
   surface: "Tag list detail",
   function: 0x0a54_c136,
   branch: 0x0a54_c158,
   // cmp r9, rax; je .empty
   check: &[0x49, 0x39, 0xc1],
   destination: 0x0a54_c5a9,
   // mov qword [rcx], r8; add rsp, 408h
   no_badge: &[0x4c, 0x89, 0x01],
};

// Keep the original displacement and the end of the instruction. A near
// jump needs the leading NOP: JMP rel32 is one byte shorter than JE rel32.
fn force_je(at: usize, code: &[u8]) -> Option<(usize, &'static [u8])> {
   let (len, displacement, patch): (_, _, &[_]) = match code {
      [0x74, rel, ..] => (2, isize::from(rel.cast_signed()), &[0xeb]),
      [0x0f, 0x84, a, b, c, d, ..] => {
         (6, i32::from_le_bytes([*a, *b, *c, *d]) as isize, &[0x90, 0xe9])
      },
      _ => return None,
   };
   Some((at.checked_add(len)?.checked_add_signed(displacement)?, patch))
}

impl Site {
   fn locate(&self, image: &Image<'_>, base: usize) -> Option<TagBadgeSkip> {
      let at = base.checked_add(self.branch)?;
      let check_at = at.checked_sub(self.check.len())?;
      let (start, end) = image.function_bounds(at)?;
      if !image.is_code(at) || start != base.checked_add(self.function)? || check_at < start
         || image.read(check_at, self.check.len())? != self.check
      {
         return None;
      }
      let (target, patch) = force_je(at, image.read(at, 6)?)?;
      if target != base.checked_add(self.destination)? || target.checked_add(self.no_badge.len())? > end
         || !image.is_code(target) || image.read(target, self.no_badge.len())? != self.no_badge
      {
         return None;
      }
      Some(TagBadgeSkip { surface: self.surface, at, patch })
   }
}

/// Finds both no-badge branches or refuses to patch this build.
///
/// The table is intentionally build-specific. A generic optional-field test could
/// skip a different sibling element or bypass drops in another build.
pub fn server_tag_badges(image: &Image<'_>) -> Found<[TagBadgeSkip; 4]> {
   if image.build_id.as_ref().map(BuildId::as_bytes) != Some(&BUILD_2334)
      || image.eh_frame_hdr.is_none() || image.pointer_width != 8
   {
      return Err("no verified badge branches for this build".to_owned());
   }
   let base = image.segments.iter().map(|segment| segment.addr).min().ok_or("no image base")?;
   let find = |site: &Site| {
      site.locate(image, base)
         .ok_or_else(|| format!("{} no-badge branch changed", site.surface))
   };
   Ok([
      find(&FRIENDS)?,
      find(&DIRECT_MESSAGES)?,
      find(&TAG_LIST)?,
      find(&TAG_LIST_DETAIL)?,
   ])
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn no_badge_patches_keep_the_shipped_targets() {
      let dm = [0x74, 0x4e];
      let friends = [0x0f, 0x84, 0x8f, 0, 0, 0];
      let tag_list = [0x0f, 0x84, 0xa1, 0x01, 0, 0];
      let tag_list_detail = [0x0f, 0x84, 0x4b, 0x04, 0, 0];
      assert_eq!(force_je(DIRECT_MESSAGES.branch, &dm), Some((0x0a81_e21d, &[0xeb][..])));
      assert_eq!(force_je(FRIENDS.branch, &friends), Some((0x0bb9_5cdb, &[0x90, 0xe9][..])));
      assert_eq!(force_je(TAG_LIST.branch, &tag_list), Some((0x0a54_c0a1, &[0x90, 0xe9][..])));
      assert_eq!(
         force_je(TAG_LIST_DETAIL.branch, &tag_list_detail),
         Some((0x0a54_c5a9, &[0x90, 0xe9][..]))
      );
      for code in [&dm[..], &friends[..], &tag_list[..], &tag_list_detail[..]] {
         let (target, prefix) = force_je(0x1000, code).unwrap();
         let mut patched = code.to_vec();
         patched[..prefix.len()].copy_from_slice(prefix);
         let lines = phoenix_hook::x86::disasm(&patched, 0x1000, 2);
         assert_eq!(lines.last().unwrap().target, Some(target));
      }
   }

   #[test]
   fn rejects_unexpected_branches_and_overflow() {
      assert!(force_je(0, &[0x74, 0x80]).is_none());
      assert!(force_je(usize::MAX, &[0x74, 0]).is_none());
      assert!(force_je(0, &[0x0f, 0x84, 0x8f]).is_none());
      assert!(force_je(0, &[0x75, 0x4e]).is_none());
   }
}

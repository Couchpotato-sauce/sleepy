//! Verified no-badge paths for Linux Phoenix build 2498.

use phoenix_hook::{image::Image, x86::call_target};

use super::{TagBadgeSkip, force_je};
use crate::Found;

struct Branch {
   surface: &'static str,
   function: (usize, usize),
   at: usize,
   compare: &'static [u8],
   stock: &'static [u8],
   destination: usize,
   empty: &'static [u8],
}

const FRIENDS: Branch = Branch {
   surface: "Friends",
   function: (0x0df3_6581, 0x0df3_b3d5),
   at: 0x0df3_8519,
   // Read the borrowed user's tag sentinel before building a badge.
   compare: &[0x48, 0x83, 0xb8, 0x40, 0x05, 0x00, 0x00, 0xff],
   stock: &[0x0f, 0x84, 0x8f, 0x00, 0x00, 0x00],
   destination: 0x0df3_85ae,
   // Move the existing 0x68-byte label into the common row assembly slot.
   empty: &[
      0x6a, 0x68, 0x59, 0x48, 0x8d, 0xbc, 0x24, 0xd0, 0x00, 0x00, 0x00, 0x48, 0x8d, 0xb4, 0x24,
      0xe0, 0x01, 0x00, 0x00, 0xf3, 0xa4,
   ],
};

const TAG_LIST_DETAIL: Branch = Branch {
   surface: "Tag list detail",
   function: (0x0cc9_40f3, 0x0cc9_46c3),
   at: 0x0cc9_4115,
   // Read the borrowed begin/end and the current output pointer/length.
   compare: &[0x4c, 0x8b, 0x0f, 0x48, 0x8b, 0x47, 0x08, 0x48, 0x8b, 0x0e, 0x4c, 0x8b, 0x46, 0x08, 0x49, 0x39, 0xc1],
   stock: &[0x0f, 0x84, 0x4b, 0x04, 0x00, 0x00],
   destination: 0x0cc9_4566,
   // Retain the output length and return without moving any input tags.
   empty: &[
      0x4c, 0x89, 0x01, 0x48, 0x81, 0xc4, 0x08, 0x04, 0x00, 0x00, 0x5b, 0x41, 0x5c, 0x41, 0x5d,
      0x41, 0x5e, 0x41, 0x5f, 0x5d, 0xc3,
   ],
};

// Verify the branch but leave it stock. Forcing it after the clone would
// abandon an owned tag; replace the call with the helper's absent result.
const DM_ROW: Branch = Branch {
   surface: "DM row",
   function: (0x0cf9_0d6d, 0x0cf9_5c5b),
   at: 0x0cf9_3e11,
   compare: &[0x48, 0x83, 0xbc, 0x24, 0xd0, 0x04, 0x00, 0x00, 0xff],
   stock: &[0x0f, 0x84, 0x8a, 0x01, 0x00, 0x00],
   destination: 0x0cf9_3fa1,
   // Mark [rsp+0xee8]+0x20 absent before calling the common row builder.
   empty: &[
      0x48, 0x83, 0x8c, 0x24, 0x08, 0x0f, 0x00, 0x00, 0xff, 0x48, 0x8d, 0xbc, 0x24, 0x58, 0x0c,
      0x00, 0x00, 0x48, 0x8d, 0xb4, 0x24, 0xc0, 0x00, 0x00, 0x00, 0xe8, 0xd5, 0x89, 0xed, 0xfd,
   ],
};
const DM_CLONE_ARGS: &[u8] = &[
   0x48, 0x8d, 0xb4, 0x24, 0x20, 0x14, 0x00, 0x00, // lea rsi,[rsp+1420h]
   0x48, 0x8d, 0xbc, 0x24, 0xd0, 0x04, 0x00, 0x00, // lea rdi,[rsp+4d0h]
];
const CLONE_CALL: [u8; 5] = [0xe8, 0xd8, 0x31, 0x73, 0xfe];
const CLONE_FUNCTION: (usize, usize) = (0x0b6c_6fe0, 0x0b6c_7095);
const CLONE_HEAD: &[u8] = &[
   0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xec, 0x60, 0x48, 0x89, 0xfb, // rbx = rdi
   0x48, 0x83, 0x3e, 0xff, 0x74, 0x77, // cmp [rsi],-1; je .absent
];
const CLONE_EMPTY: usize = 0x0b6c_7069;
const CLONE_EMPTY_BYTES: &[u8] = &[
   0x48, 0x83, 0x0b, 0xff, 0x48, 0x89, 0xd8, // or qword [rbx],-1; mov rax,rbx
   0x48, 0x83, 0xc4, 0x60, 0x5b, 0x41, 0x5e, 0x41, 0x5f, 0xc3, // epilogue and ret
];
// The next cmp sets the flags again, and the empty path doesn't use the call's rax.
const MAKE_ABSENT: [u8; CLONE_CALL.len()] = [0x48, 0x83, 0x0f, 0xff, 0x90]; // or qword [rdi],-1; nop

const DM_HEADER: Branch = Branch {
   surface: "DM header tag",
   function: (0x0cf8_f260, 0x0cf8_f4f9),
   at: 0x0cf8_f276,
   compare: &[0x48, 0x83, 0x3e, 0xff],
   stock: &[0x74, 0x35],
   destination: 0x0cf8_f2ad,
   // Set the optional element to -3; the caller still owns its tag props.
   empty: &[0x48, 0xc7, 0x84, 0x24, 0x30, 0x03, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff],
};

const USER_TAG_RECORD: Branch = Branch {
   surface: "User tag record",
   function: (0x0b77_2f89, 0x0b77_35d1),
   at: 0x0b77_3405,
   compare: &[0x49, 0x83, 0xbe, 0xc0, 0x00, 0x00, 0x00, 0xff],
   stock: &[0x74, 0x18],
   destination: 0x0b77_341f,
   // Set [rsp+0x50] to -1 instead of cloning into the record's +0x130 slot.
   empty: &[0x48, 0x83, 0x4c, 0x24, 0x50, 0xff],
};

fn rebase(base: usize, (start, end): (usize, usize)) -> Option<(usize, usize)> {
   Some((base.checked_add(start)?, base.checked_add(end)?))
}

fn code_eq(image: &Image<'_>, (start, end): (usize, usize), at: usize, bytes: &[u8]) -> bool {
   at >= start
      && at.checked_add(bytes.len()).is_some_and(|stop| stop <= end)
      && image.is_code(at)
      && image.read(at, bytes.len()) == Some(bytes)
}

impl Branch {
   fn check(&self, image: &Image<'_>, base: usize) -> Option<(usize, &'static [u8])> {
      let at = base.checked_add(self.at)?;
      let before = at.checked_sub(self.compare.len())?;
      let (target, patch) = force_je(at, self.stock)?;
      let bounds = rebase(base, self.function)?;
      if image.function_bounds(at)? != bounds
         || target != base.checked_add(self.destination)?
         || !code_eq(image, bounds, before, self.compare)
         || !code_eq(image, bounds, at, self.stock)
         || !code_eq(image, bounds, target, self.empty)
      {
         return None;
      }
      Some((at, patch))
   }
}

fn dm_row(image: &Image<'_>, base: usize) -> Option<TagBadgeSkip> {
   let (branch, _) = DM_ROW.check(image, base)?;
   let at = branch.checked_sub(DM_ROW.compare.len() + CLONE_CALL.len())?;
   let args = at.checked_sub(DM_CLONE_ARGS.len())?;
   let row = rebase(base, DM_ROW.function)?;
   let clone = rebase(base, CLONE_FUNCTION)?;
   if !code_eq(image, row, args, DM_CLONE_ARGS)
      || !code_eq(image, row, at, &CLONE_CALL)
      || call_target(image, &CLONE_CALL, at)? != (CLONE_CALL.len(), clone.0)
      || image.function_bounds(clone.0)? != clone
      || !code_eq(image, clone, clone.0, CLONE_HEAD)
      || !code_eq(image, clone, base.checked_add(CLONE_EMPTY)?, CLONE_EMPTY_BYTES)
   {
      return None;
   }
   Some(TagBadgeSkip { surface: DM_ROW.surface, at, patch: &MAKE_ABSENT })
}

pub(super) fn locate(image: &Image<'_>, base: usize) -> Found<[TagBadgeSkip; 5]> {
   let find = |site: &Branch| {
      site.check(image, base)
         .map(|(at, patch)| TagBadgeSkip { surface: site.surface, at, patch })
         .ok_or_else(|| format!("{} no-badge branch changed", site.surface))
   };
   Ok([
      find(&FRIENDS)?,
      find(&TAG_LIST_DETAIL)?,
      dm_row(image, base).ok_or("DM row clone or no-badge branch changed")?,
      find(&DM_HEADER)?,
      find(&USER_TAG_RECORD)?,
   ])
}

#[cfg(test)]
mod tests {
   use phoenix_hook::x86::disasm;

   use super::*;

   #[test]
   fn forced_branches_keep_their_destinations() {
      let base = 0x5500_0000_0000;
      for site in [FRIENDS, TAG_LIST_DETAIL, DM_HEADER, USER_TAG_RECORD] {
         let at = base + site.at;
         let (target, patch) = force_je(at, site.stock).unwrap();
         assert_eq!(target, base + site.destination);
         let mut code = site.stock.to_vec();
         code[..patch.len()].copy_from_slice(patch);
         let ops = disasm(&code, at, 2);
         let jump = ops.last().unwrap();
         assert!(jump.text.starts_with("jmp "));
         assert_eq!(jump.target, Some(target));
         assert_eq!(jump.addr + jump.len, at + site.stock.len());
      }
   }

   #[test]
   fn dm_row_writes_the_absent_result_and_keeps_its_branch() {
      let mut code = DM_CLONE_ARGS.to_vec();
      code.extend_from_slice(&MAKE_ABSENT);
      code.extend_from_slice(DM_ROW.compare);
      code.extend_from_slice(DM_ROW.stock);
      let ops = disasm(&code, DM_ROW.at + DM_ROW.stock.len() - code.len(), usize::MAX);
      assert_eq!(ops.len(), 6);
      assert_eq!(ops[1].text, "lea rdi,[rsp+4D0h]");
      assert_eq!(ops[2].text, "or qword ptr [rdi],FFFFFFFFFFFFFFFFh");
      assert_eq!(ops[3].text, "nop");
      assert_eq!(ops[4].text, "cmp qword ptr [rsp+4D0h],FFFFFFFFFFFFFFFFh");
      assert_eq!(ops[5].addr, DM_ROW.at);
      assert_eq!(ops[5].target, Some(DM_ROW.destination));
   }
}

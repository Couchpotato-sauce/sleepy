//! Verified no-badge paths for exact Linux Phoenix builds.
//!
//! A generic optional-field test could skip a different sibling element or
//! bypass drops in another build. Select a recipe by build ID before checking
//! its individual sites.

use phoenix_hook::{image::Image, x86::call_target};

use crate::Found;

mod linux_101081;

/// The verified in-place write that makes a tag row take its no-badge path.
#[derive(Clone, Copy, Debug)]
pub struct TagBadgeSkip {
   pub surface: &'static str,
   pub at:      usize,
   pub patch:   &'static [u8],
}

pub(super) struct Branch {
   pub surface:     &'static str,
   pub function:    (usize, usize),
   pub at:          usize,
   pub compare:     &'static [u8],
   pub stock:       &'static [u8],
   pub destination: usize,
   pub empty:       &'static [u8],
}

pub(super) struct DmRowClone {
   pub args:              &'static [u8],
   pub call:              [u8; 5],
   pub clone_function:    (usize, usize),
   pub clone_head:        &'static [u8],
   pub clone_empty:       usize,
   pub clone_empty_bytes: &'static [u8],
   pub make_absent:       [u8; 5],
}

pub(super) struct Recipe {
   pub friends:         Branch,
   pub tag_list_detail: Branch,
   pub dm_row:          Branch,
   pub dm_clone:        DmRowClone,
   pub dm_header:       Branch,
   pub user_tag_record: Branch,
   pub clan_tag_render: Branch,
   pub message_badge:   Branch,
   pub message_preview: Branch,
}

/// Finds all the verified writes for this build or returns no recipe.
/// Each build has its own set of supported surfaces.
pub fn server_tag_badges(image: &Image<'_>) -> Found<Vec<TagBadgeSkip>> {
   const UNSUPPORTED: &str = "no verified badge branches for this build";
   if image.eh_frame_hdr.is_none() || image.pointer_width != 8 {
      return Err(UNSUPPORTED.to_owned());
   }
   let base = || image.segments.iter().map(|segment| segment.addr).min().ok_or("no image base");
   if super::is_101081(image) {
      return locate_recipe(image, base()?, &linux_101081::RECIPE).map(Vec::from);
   }
   Err(UNSUPPORTED.to_owned())
}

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

fn check_dm_row(
   image: &Image<'_>,
   base: usize,
   row_branch: &Branch,
   clone: &'static DmRowClone,
) -> Option<TagBadgeSkip> {
   let (branch, _) = row_branch.check(image, base)?;
   let at = branch.checked_sub(row_branch.compare.len() + clone.call.len())?;
   let args = at.checked_sub(clone.args.len())?;
   let row = rebase(base, row_branch.function)?;
   let clone_bounds = rebase(base, clone.clone_function)?;
   if !code_eq(image, row, args, clone.args)
      || !code_eq(image, row, at, &clone.call)
      || call_target(image, &clone.call, at)? != (clone.call.len(), clone_bounds.0)
      || image.function_bounds(clone_bounds.0)? != clone_bounds
      || !code_eq(image, clone_bounds, clone_bounds.0, clone.clone_head)
      || !code_eq(
         image,
         clone_bounds,
         base.checked_add(clone.clone_empty)?,
         clone.clone_empty_bytes,
      )
   {
      return None;
   }
   Some(TagBadgeSkip {
      surface: row_branch.surface,
      at,
      patch: &clone.make_absent,
   })
}

fn locate_recipe(image: &Image<'_>, base: usize, recipe: &'static Recipe) -> Found<[TagBadgeSkip; 8]> {
   let find = |site: &Branch| {
      site
         .check(image, base)
         .map(|(at, patch)| TagBadgeSkip {
            surface: site.surface,
            at,
            patch,
         })
         .ok_or_else(|| format!("{} no-badge branch changed", site.surface))
   };
   Ok([
      find(&recipe.friends)?,
      find(&recipe.tag_list_detail)?,
      check_dm_row(image, base, &recipe.dm_row, &recipe.dm_clone)
         .ok_or("DM row clone or no-badge branch changed")?,
      find(&recipe.dm_header)?,
      find(&recipe.user_tag_record)?,
      find(&recipe.clan_tag_render)?,
      find(&recipe.message_badge)?,
      find(&recipe.message_preview)?,
   ])
}

#[cfg(test)]
mod tests {
   use phoenix_hook::x86::disasm;

   use super::*;

   fn check_recipe(recipe: &Recipe, expected_dm_cmp: &str) {
      let base = 0x5500_0000_0000;
      for site in [
         &recipe.friends,
         &recipe.tag_list_detail,
         &recipe.dm_header,
         &recipe.user_tag_record,
         &recipe.clan_tag_render,
         &recipe.message_badge,
         &recipe.message_preview,
      ] {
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

      let mut code = recipe.dm_clone.args.to_vec();
      code.extend_from_slice(&recipe.dm_clone.make_absent);
      code.extend_from_slice(recipe.dm_row.compare);
      code.extend_from_slice(recipe.dm_row.stock);
      let ops = disasm(&code, recipe.dm_row.at + recipe.dm_row.stock.len() - code.len(), usize::MAX);
      assert_eq!(ops.len(), 6);
      assert_eq!(ops[2].text, "or qword ptr [rdi],FFFFFFFFFFFFFFFFh");
      assert_eq!(ops[3].text, "nop");
      assert_eq!(ops[4].text, expected_dm_cmp);
      assert_eq!(ops[5].addr, recipe.dm_row.at);
      assert_eq!(ops[5].target, Some(recipe.dm_row.destination));
   }

   #[test]
   fn recipes_keep_branch_and_clone_invariants() {
      check_recipe(&linux_101081::RECIPE, "cmp qword ptr [rsp+4E0h],FFFFFFFFFFFFFFFFh");
   }
}

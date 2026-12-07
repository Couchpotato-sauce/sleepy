//! Where Desktop Phoenix (`Discord.exe` on Windows, `discord-phoenix` on
//! Linux) keeps what the runtime patches.
//!
//! Found from strings, call graphs and instruction shapes. Exact-build recipes
//! additionally check the build ID, instruction bytes, and branch destination.
//! `sigscan check` runs the locators against the offline image.
//!
//! Most locators run on both builds. What
//! differs is isolated here: argument registers and prologues come from the
//! image's [`Abi`], [`call_target`] follows the GOT calls ELF builds make, and
//! [`literal`] finds strings ELF packs without a trailing NUL.

use std::{
   collections::{
      HashMap,
      HashSet,
   },
   sync::{
      Arc,
      Mutex,
      PoisonError,
   },
};

use phoenix_hook::{
   image::{
      BuildId,
      Image,
   },
   pattern::Pattern,
   x86::{
      Abi,
      Line,
      Register,
      call_target,
      disasm,
      jump_target,
   },
};

use crate::{
   Found,
   StaffField,
   one,
};

mod store_persist;
mod tag_badges;
pub use store_persist::{
   DEFAULT_DEBOUNCE_SECS,
   DEFAULT_SQLITE_CACHE_KIB,
   STOCK_DEBOUNCE_SECS,
   STOCK_SQLITE_CACHE_KIB,
   StorePersistPatch,
   store_persist,
};
pub use tag_badges::{TagBadgeSkip, server_tag_badges};

const LINUX_2498_BUILD_ID: [u8; 20] = [
   0xd4, 0x21, 0x3d, 0x3f, 0x6d, 0x59, 0x5e, 0x3b, 0x87, 0x98, 0x25, 0x6a, 0x40, 0x25, 0xd5, 0x78,
   0x9d, 0xfa, 0x13, 0x51,
];

const LINUX_100825_BUILD_ID: [u8; 20] = [
   0xd6, 0x31, 0x69, 0xef, 0xf1, 0x2b, 0xb3, 0xb2, 0xd5, 0x58, 0xd4, 0x31, 0x23, 0x08, 0x59, 0xba,
   0x1d, 0x53, 0x91, 0xa4,
];

/// Whether the image is the verified Linux 2498 build.
#[must_use]
pub fn is_2498(image: &Image<'_>) -> bool {
   image.build_id.as_ref().map(BuildId::as_bytes) == Some(&LINUX_2498_BUILD_ID)
}

/// Whether the image is the installed Linux 2.0.100825 build.
#[must_use]
pub fn is_100825(image: &Image<'_>) -> bool {
   image.build_id.as_ref().map(BuildId::as_bytes) == Some(&LINUX_100825_BUILD_ID)
}

/// Win64 `MessageRow::render` and `build_message_body` prologue: 8 pushes and
/// `mov eax, imm32`, before `call __chkstk`.
const ROW_PROLOGUE: Pattern = Pattern::new("55 41 57 41 56 41 55 41 54 56 57 53 B8 ?? ?? ?? ??");
const ROW_PROLOGUE_LEN: usize = 17;
/// Win64 `host::section`, `WindowRoot::render`, and `Store::delete_message`
/// prologue: 8 pushes and `sub rsp, imm32`.
const FRAME_PROLOGUE: Pattern =
   Pattern::new("55 41 57 41 56 41 55 41 54 56 57 53 48 81 EC ?? ?? ?? ??");
const FRAME_PROLOGUE_LEN: usize = 19;
/// Win64 `libdiscord_media::fetch` prologue: 6 pushes and `sub rsp, imm32`.
const MEDIA_FETCH_PROLOGUE: Pattern = Pattern::new("55 41 57 41 56 56 57 53 48 81 EC ?? ?? ?? ??");
const MEDIA_FETCH_PROLOGUE_LEN: usize = 15;

/// A function entry [`Image::hook_entry`] can displace: whole instructions
/// with no RIP-relative operand, at least 14 bytes.
#[derive(Clone, Copy, Debug)]
pub struct Prologue {
   pub pattern: Pattern,
   pub len:     usize,
}

impl Prologue {
   #[must_use]
   pub fn at(self, image: &Image<'_>, func: usize) -> bool {
      image
         .read(func, self.len)
         .is_some_and(|head| self.pattern.matches_at(head))
   }
}

/// The prologues of the functions the runtime hooks.
#[derive(Clone, Copy)]
pub struct Prologues {
   /// `MessageRow::render`, `build_message_body` and `MessageContextMenu`.
   pub row:         Prologue,
   /// `host::section`, `Workspace::render_overlays`, `Store::delete_message`
   /// and `ReqwestTransport::send`.
   pub frame:       Prologue,
   pub media_fetch: Prologue,
   /// `getEmojiUnavailableReason`, a leaf: its first four instructions on
   /// Win64, five on System V, up to the `jne`.
   pub emoji_check: Prologue,
}

impl Prologues {
   /// Win64 saves `rsi` and `rdi` too, and probes frames over a page with
   /// `__chkstk`. System V probes them inline after the same `sub rsp`.
   #[must_use]
   pub const fn of(abi: Abi) -> Self {
      const SYSV_FRAME: Prologue = Prologue {
         pattern: Pattern::new("55 41 57 41 56 41 55 41 54 53 48 81 EC ?? ?? ?? ??"),
         len:     17,
      };
      match abi {
         Abi::Win64 => {
            Self {
               row:         Prologue {
                  pattern: ROW_PROLOGUE,
                  len:     ROW_PROLOGUE_LEN,
               },
               frame:       Prologue {
                  pattern: FRAME_PROLOGUE,
                  len:     FRAME_PROLOGUE_LEN,
               },
               media_fetch: Prologue {
                  pattern: MEDIA_FETCH_PROLOGUE,
                  len:     MEDIA_FETCH_PROLOGUE_LEN,
               },
               emoji_check: Prologue {
                  pattern: Pattern::new("44 0F B6 ?? ?? B0 03 45 89 ?? 41 83 ?? 02"),
                  len:     14,
               },
            }
         },
         Abi::SysV => {
            Self {
               row:         SYSV_FRAME,
               frame:       SYSV_FRAME,
               media_fetch: SYSV_FRAME,
               emoji_check: Prologue {
                  pattern: Pattern::new("0F B6 ?? ?? B0 03 89 ?? 83 ?? 02 83 ?? 0E"),
                  len:     14,
               },
            }
         },
      }
   }
}

const fn prologues(image: &Image<'_>) -> Prologues {
   Prologues::of(Abi::of(image))
}

/// The 3-bit register number and its REX extension bit.
fn reg(register: Register) -> (u8, u8) {
   let number = u8::try_from(register.number()).unwrap_or(0);
   (number & 7, number >> 3 & 1)
}

/// `mov r32, imm32`, up to the immediate.
fn mov_imm32(register: Register) -> Vec<u8> {
   match reg(register) {
      (number, 0) => vec![0xB8 | number],
      (number, _) => vec![0x41, 0xB8 | number],
   }
}

/// The two ways a register gets a small constant: `mov r32, imm32`, and
/// `push imm8; pop r64`, which size-optimized builds prefer.
pub(crate) fn imm_loads(register: Register, value: u8) -> [Vec<u8>; 2] {
   let mut mov = mov_imm32(register);
   mov.extend([value, 0, 0, 0]);
   let pop = match reg(register) {
      (number, 0) => vec![0x6A, value, 0x58 | number],
      (number, _) => vec![0x6A, value, 0x41, 0x58 | number],
   };
   [mov, pop]
}

/// `cmp r8, imm8` on a register's low byte.
#[cfg(feature = "sigscan")]
fn cmp_byte(register: Register, value: u8) -> Vec<u8> {
   match reg(register) {
      (number, 1) => vec![0x41, 0x80, 0xF8 | number, value],
      (number, _) if number >= 4 => vec![0x40, 0x80, 0xF8 | number, value],
      (number, _) => vec![0x80, 0xF8 | number, value],
   }
}

/// The displacement of `lea register, [base + disp8|disp32]` at the start
/// of `code`, whatever the base. Build 2383 can use a disp32 here.
#[cfg(feature = "sigscan")]
fn lea_disp(code: &[u8], register: Register) -> Option<i32> {
   let (number, ext) = reg(register);
   let [rex, 0x8D, modrm, ..] = *code else {
      return None;
   };
   let rest = code.get(3..)?;
   let mod_bits = modrm >> 6;
   // `rsp` and `rbp` bases address the stack, not a struct.
   if rex & 0xFC != 0x48 | ext << 2
      || modrm & 0x38 != number << 3
      || !matches!(mod_bits, 1 | 2)
      || matches!(modrm & 7, 4 | 5)
   {
      return None;
   }
   match mod_bits {
      1 => rest.first().map(|&disp| i32::from(disp.cast_signed())),
      2 => rest
         .get(..4)
         .map(|disp| i32::from_le_bytes([disp[0], disp[1], disp[2], disp[3]])),
      _ => None,
   }
}

/// The size of the first `alloc(size, 8)` in `code`: `mov arg0, size` and
/// then the alignment into `arg1`.
fn alloc_size(abi: Abi, code: &[u8]) -> Option<usize> {
   let size = mov_imm32(abi.arg(0));
   let aligns = imm_loads(abi.arg(1), 8);
   (0..code.len()).find_map(|at| {
      let rest = code.get(at..)?;
      let imm = rest.strip_prefix(size.as_slice())?.get(..4)?;
      aligns
         .iter()
         .any(|align| rest[size.len() + 4..].starts_with(align))
         .then(|| u32::from_le_bytes(imm.try_into().unwrap_or_default()) as usize)
   })
}

/// `lea r64, [rip + disp32]`, up to the displacement.
fn lea_rip(register: Register) -> [u8; 3] {
   let (number, ext) = reg(register);
   [0x48 | ext << 2, 0x8D, 0x05 | number << 3]
}

/// `op r64, [base + disp8]` with `REX.W`, up to the displacement. `base` is
/// never `rsp` or `r12`, which need a SIB byte.
fn rm_disp8(op: u8, register: Register, base: Register) -> [u8; 3] {
   let ((number, ext), (base, base_ext)) = (reg(register), reg(base));
   [0x48 | ext << 2 | base_ext, op, 0x40 | number << 3 | base]
}

/// Copies of the string literal `text`. COFF builds end each literal with a
/// NUL, which tells `text` from a longer literal starting with it. LLD packs
/// ELF literals back to back, so there every copy counts.
fn literal(image: &Image<'_>, text: &[u8]) -> Vec<usize> {
   match Abi::of(image) {
      Abi::Win64 => image.find_bytes(&[text, b"\0"].concat()),
      Abi::SysV => image.find_bytes(text),
   }
}

/// What the runtime fixes at compile time. Every Mana and GPUI struct it builds
/// is decoded from the binary instead, and must fit the scratch buffer it is
/// built in.
pub mod layout {
   /// Bytes reserved for a `gpui::Div`, which is moved by value everywhere.
   pub const DIV_CAP: usize = 0x100;
   /// Bytes reserved for each other Mana struct (`Switch`, `Button`, `Modal`,
   /// `TextInput`, `TextArea`, `MenuItem`).
   pub const SCRATCH_CAP: usize = 0x800;
   /// `gpui::AnyElement`, a boxed element and its vtable.
   pub const ANY_ELEMENT: usize = 0x20;
   /// `gpui::Entity<T>`: id, `Weak` and `TypeId`.
   pub const ENTITY: usize = 0x20;
}

/// Code references as `target << 32 | site` RVAs sorted by target: every
/// [`call_target`] into code, or every RIP-relative `lea`. One pass replaces a
/// `.text` scan per lookup, about a second each on `Discord.exe`.
struct RefIndex {
   key:  (usize, usize, u64),
   base: usize,
   refs: Vec<u64>,
}

static CALLS: Mutex<Option<Arc<RefIndex>>> = Mutex::new(None);
static LEAS: Mutex<Option<Arc<RefIndex>>> = Mutex::new(None);

/// The shared index in `cache` for `image`, built on first use from the
/// `(site, target)` pairs `refs` finds in each executable segment.
fn ref_index(
   image: &Image<'_>,
   cache: &Mutex<Option<Arc<RefIndex>>>,
   refs: impl Fn(usize, &[u8], &mut dyn FnMut(usize, usize)),
) -> Arc<RefIndex> {
   let base = image
      .segments
      .iter()
      .map(|segment| segment.addr)
      .min()
      .unwrap_or(0);
   let code_len = image
      .segments
      .iter()
      .filter(|segment| segment.executable)
      .map(|segment| segment.bytes.len())
      .sum();
   let build = image.build_id.as_ref().map_or(0, |id| {
      id.as_bytes().iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
         (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
      })
   });
   let key = (base, code_len, build);
   let mut cached = cache.lock().unwrap_or_else(PoisonError::into_inner);
   if let Some(index) = cached.as_ref().filter(|index| index.key == key) {
      return Arc::clone(index);
   }
   let rva = |addr: usize| {
      addr
         .checked_sub(base)
         .and_then(|rva| u32::try_from(rva).ok())
         .map(u64::from)
   };
   let mut all = Vec::new();
   for segment in image.segments.iter().filter(|segment| segment.executable) {
      refs(segment.addr, &segment.bytes, &mut |site, target| {
         if let (Some(target), Some(site)) = (rva(target), rva(site)) {
            all.push(target << 32 | site);
         }
      });
   }
   all.sort_unstable();
   let index = Arc::new(RefIndex {
      key,
      base,
      refs: all,
   });
   *cached = Some(Arc::clone(&index));
   index
}

/// Every call into code.
fn call_index(image: &Image<'_>) -> Arc<RefIndex> {
   ref_index(image, &CALLS, |addr, bytes, push| {
      for offset in memchr::memchr2_iter(0xE8, 0xFF, bytes) {
         if let Some((_, callee)) = call_target(image, &bytes[offset..], addr + offset)
            && image.is_code(callee)
         {
            push(addr + offset, callee);
         }
      }
   })
}

/// Every `lea r, [rip + disp32]`, any REX.
fn lea_index(image: &Image<'_>) -> Arc<RefIndex> {
   ref_index(image, &LEAS, |addr, bytes, push| {
      for pos in memchr::memchr_iter(0x8D, bytes) {
         let (Some(&rex), Some(&modrm), Some(disp)) = (
            pos.checked_sub(1).and_then(|at| bytes.get(at)),
            bytes.get(pos + 1),
            bytes.get(pos + 2..pos + 6),
         ) else {
            continue;
         };
         if rex & 0xF0 != 0x40 || modrm & 0xC7 != 0x05 {
            continue;
         }
         let disp = i32::from_le_bytes([disp[0], disp[1], disp[2], disp[3]]);
         if let Some(target) = (addr + pos + 6).checked_add_signed(disp as isize) {
            push(addr + pos - 1, target);
         }
      }
   })
}

/// Frees the shared indexes once every locator has run.
pub fn release_call_index() {
   *CALLS.lock().unwrap_or_else(PoisonError::into_inner) = None;
   *LEAS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

impl RefIndex {
   /// The sites referencing a target in `targets`, as `(site, target)` in
   /// target then site order.
   fn range(&self, targets: std::ops::RangeInclusive<usize>) -> Vec<(usize, usize)> {
      let rva = |addr: usize| {
         u64::try_from(addr.saturating_sub(self.base))
            .unwrap_or(u64::MAX)
            .min(u64::from(u32::MAX))
      };
      let (low, high) = (rva(*targets.start()), rva(*targets.end()));
      if *targets.end() < self.base {
         return Vec::new();
      }
      let start = self.refs.partition_point(|&r| r >> 32 < low);
      let end = self.refs.partition_point(|&r| r >> 32 <= high);
      self.refs[start..end]
         .iter()
         .map(|&r| {
            (
               self.base + (r & 0xFFFF_FFFF) as usize,
               self.base + (r >> 32) as usize,
            )
         })
         .collect()
   }

   /// The sites referencing `target`, in address order.
   fn sites(&self, target: usize) -> impl Iterator<Item = usize> {
      self
         .range(target..=target)
         .into_iter()
         .map(|(site, _)| site)
   }

   /// `(site, target)` for every reference whose target passes `keep`.
   fn matching(&self, keep: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
      self
         .refs
         .iter()
         .map(|&r| {
            (
               self.base + (r & 0xFFFF_FFFF) as usize,
               self.base + (r >> 32) as usize,
            )
         })
         .filter(|&(_, target)| keep(target))
         .collect()
   }
}

/// `mov [base + d], ptr; lea vt, [rip + vtable]; mov [base + d + 8], vt`,
/// storing an `Rc<dyn Fn>`, and the `mov ecx, size` of the return copy that
/// may follow within 16 bytes.
fn rc_store(code: &[u8]) -> Option<(usize, Option<usize>)> {
   // `mov [base + disp], src` as `(base, src, disp, len)`.
   let mem = |at: usize| -> Option<(u8, u8, usize, usize)> {
      let (rex, op, modrm) = (*code.get(at)?, *code.get(at + 1)?, *code.get(at + 2)?);
      if rex & 0xFA != 0x48 || op != 0x89 || modrm & 7 == 4 {
         return None;
      }
      let (base, src) = (
         (rex & 1) << 3 | modrm & 7,
         (rex >> 2 & 1) << 3 | modrm >> 3 & 7,
      );
      match modrm >> 6 {
         1 => Some((base, src, usize::from(*code.get(at + 3)?), 4)),
         2 => {
            let disp = code.get(at + 3..at + 7)?;
            Some((
               base,
               src,
               u32::from_le_bytes(disp.try_into().ok()?) as usize,
               7,
            ))
         },
         _ => None,
      }
   };
   (0..code.len()).find_map(|at| {
      let (base, _, field, len) = mem(at)?;
      let lea = at + len;
      let [rex, 0x8D, modrm] = *code.get(lea..lea + 3)? else {
         return None;
      };
      if rex & 0xFB != 0x48 || modrm & 0xC7 != 0x05 {
         return None;
      }
      let vtable = (rex >> 2 & 1) << 3 | modrm >> 3 & 7;
      let (base2, src2, next, len2) = mem(lea + 7)?;
      if base2 != base || src2 != vtable || next != field + 8 {
         return None;
      }
      let tail = code.get(lea + 7 + len2..).unwrap_or_default();
      let tail = &tail[..tail.len().min(16)];
      let copy = tail
         .windows(5)
         .find(|w| w[0] == 0xB9)
         .filter(|_| tail.windows(2).any(|w| w == [0xF3, 0xA4]))
         .map(|w| u32::from_le_bytes([w[1], w[2], w[3], w[4]]) as usize);
      Some((field, copy))
   })
}

/// The field a `SharedString` setter replaces: `movzx eax, byte [reg + d];
/// cmp al, 0xff; ...; cmp al, 0x19`, the drop of the old value.
fn shared_string_setter(code: &[u8]) -> Option<usize> {
   (0..code.len()).find_map(|at| {
      let w = code.get(at..at + 9)?;
      if w[0..2] != [0x0F, 0xB6] || w[2] & 0xF8 != 0x80 || w[2] == 0x84 || w[7..9] != [0x3C, 0xFF] {
         return None;
      }
      let after = code.get(at + 9..(at + 21).min(code.len()))?;
      after
         .windows(2)
         .any(|w| w == [0x3C, 0x19])
         .then(|| u32::from_le_bytes([w[3], w[4], w[5], w[6]]) as usize)
   })
}

/// Offsets of `mov byte [reg + d8], 0xff` stores, a `None` written into an
/// `Option<SharedString>`.
fn none_stores(code: &[u8]) -> Vec<usize> {
   code
      .windows(4)
      .filter(|w| w[0] == 0xC6 && w[1] & 0xF8 == 0x40 && w[1] != 0x44 && w[3] == 0xFF)
      .map(|w| usize::from(w[2]))
      .collect()
}

/// The 32-bit immediate after the first `prefix`.
fn imm_after(code: &[u8], prefix: &[u8]) -> Option<usize> {
   let at = code.windows(prefix.len()).position(|w| w == prefix)? + prefix.len();
   let imm = code.get(at..at + 4)?;
   Some(u32::from_le_bytes(imm.try_into().ok()?) as usize)
}

fn function_code<'a>(image: &'a Image<'_>, func: usize, name: &str) -> Found<&'a [u8]> {
   let (start, end) = image
      .function_bounds(func)
      .ok_or_else(|| format!("{name} has no unwind entry"))?;
   image
      .read(start, end - start)
      .ok_or_else(|| format!("{name} is unmapped"))
}

fn fits(name: &str, size: usize, cap: usize) -> Found<usize> {
   if size == 0 || size > cap {
      return Err(format!(
         "{name} is {size:#x} bytes, the runtime reserves {cap:#x}"
      ));
   }
   Ok(size)
}

fn imm32(image: &Image<'_>, at: usize) -> Option<usize> {
   image.read_u32(at).map(|value| value as usize)
}

fn rel32_target(image: &Image<'_>, field: usize) -> Option<usize> {
   let rel = image.read_u32(field)?.cast_signed();
   (field + 4).checked_add_signed(rel as isize)
}

/// Starts of the `lea reg, [rip + target]` instructions, in address order.
pub(crate) fn lea_refs(image: &Image<'_>, target: usize) -> Vec<usize> {
   lea_index(image).sites(target).collect()
}

/// [`lea_refs`] for every target.
fn lea_refs_many(image: &Image<'_>, targets: &[usize]) -> HashMap<usize, Vec<usize>> {
   let index = lea_index(image);
   targets
      .iter()
      .map(|&target| (target, index.sites(target).collect::<Vec<_>>()))
      .filter(|(_, sites)| !sites.is_empty())
      .collect()
}

/// `(site, callee)` for every `call rel32` whose callee passes `keep`.
fn call_sites(image: &Image<'_>, keep: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
   call_index(image).matching(keep)
}

/// The functions that call `callee`.
fn callers(image: &Image<'_>, callee: usize) -> HashSet<usize> {
   call_index(image)
      .sites(callee)
      .filter_map(|site| Some(image.function_bounds(site)?.0))
      .collect()
}

/// Calls in `[start, start + len)` to what looks like a function entry, in
/// order.
fn calls_in(image: &Image<'_>, start: usize, len: usize) -> Vec<(usize, usize)> {
   let Some(bytes) = image.read(start, len) else {
      return Vec::new();
   };
   // A `call rel32` decoded at the wrong offset lands anywhere in `.text`, so
   // its target must also open like a function, and not sit inside one the
   // unwind table bounds. Linux build 2233's TesterUpdates page holds such a
   // false call into the middle of a function right before `ActionRow`.
   let entry = |target: usize| {
      if image
         .function_bounds(target)
         .is_some_and(|(start, _)| start != target)
      {
         return false;
      }
      image.is_function(target)
         || image.read(target, 1).is_some_and(|first| {
            matches!(
               first[0],
               0xE9
                  | 0x48
                  | 0x4C
                  | 0x40
                  | 0x41
                  | 0x55
                  | 0x53
                  | 0x56
                  | 0x57
                  | 0x89
                  | 0x8B
                  | 0xB8
                  | 0x31
                  | 0x33
            )
         })
   };
   let mut out = Vec::new();
   let mut idx = 0;
   while idx < bytes.len() {
      if let Some((size, target)) = call_target(image, &bytes[idx..], start + idx)
         && image.is_code(target)
         && (bytes[idx] == 0xFF || entry(target))
      {
         out.push((start + idx, target));
         idx += size;
         continue;
      }
      idx += 1;
   }
   out
}

/// The calls `func` makes before its first `ret`, a tail jump to another
/// function counting as the last. ELF builds place their unwind landing pads
/// after the `ret`, where Win64 keeps them out of line.
fn straight_calls(image: &Image<'_>, func: usize) -> Vec<(usize, usize)> {
   let Ok(code) = function_code(image, func, "") else {
      return Vec::new();
   };
   let lines = phoenix_hook::x86::disasm(code, func, usize::MAX);
   let body = func..func + code.len();
   // A jump inside the function is a branch of it, not where it ends.
   let end = lines
      .iter()
      .position(|line| {
         is_ret(&line.text)
            || line.text.starts_with("jmp ")
               && line.target.is_none_or(|target| !body.contains(&target))
      })
      .unwrap_or(lines.len());
   let mut calls = calls_in(
      image,
      func,
      lines.get(end).map_or(code.len(), |line| line.addr - func),
   );
   if let Some(line) = lines.get(end)
      && let Some(target) = jump_target(image, &code[line.addr - func..], line.addr)
      && image.is_function(target)
   {
      calls.push((line.addr, target));
   }
   calls
}

/// The distinct code targets of calls in `[start, end)`.
pub(crate) fn callees(image: &Image<'_>, start: usize, end: usize) -> Vec<usize> {
   let Some(bytes) = image.read(start, end.saturating_sub(start)) else {
      return Vec::new();
   };
   let mut out = Vec::new();
   for idx in 0..bytes.len() {
      if let Some((_, target)) = call_target(image, &bytes[idx..], start + idx)
         && image.is_code(target)
         && !out.contains(&target)
      {
         out.push(target);
      }
   }
   out
}

/// The Alpha build-expiry state function and its own "not expiring" return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct BuildExpiry {
   /// The state function the runtime can rewrite.
   pub state: usize,
   /// The `xor eax, eax; ret` its channel check falls through to.
   pub tail:  usize,
   pub len:   usize,
}

/// The entry check: channel byte at `+0x11` (or `+0x12`) is zero, else return
/// "not expiring". Its fall-through is the tail used for the rewrite.
const EXPIRY_PREFIXES: [Pattern; 2] = [
   Pattern::new("80 ?? 11 00 74 03 31 C0 C3"),
   Pattern::new("80 ?? 12 00 74 03 31 C0 C3"),
];

/// Finds the Alpha `build_expiry` state function.
///
/// It checks the release channel, holds the 14-day and 7-day constants,
/// scales the build stamp by 1000, and has a tail that returns zero. Copying
/// that tail over the entry keeps a build past its window connecting.
pub fn build_expiry(image: &Image<'_>) -> Found<BuildExpiry> {
   // The cached shape is rechecked by [`build_expiry_ok`].
   const EXPIRY: [u8; 4] = (14 * 86_400_000_u32).to_le_bytes();
   const NAG: [u8; 4] = (7 * 86_400_000_u32).to_le_bytes();
   const DAYS_ADD: [u8; 2] = [0x48, 0x05];
   const NAG_CMP: [u8; 2] = [0x48, 0x3D];
   const STAMP: [u8; 5] = [0xB8, 0xE8, 0x03, 0x00, 0x00];
   let mut found = Vec::new();
   for prefix in EXPIRY_PREFIXES {
      for state in image.scan(prefix) {
         // A field or table can contain the same bytes; only a function entry
         // can be rewritten with its own tail.
         let Some((start, end)) = image.function_bounds(state) else {
            continue;
         };
         if start != state {
            continue;
         }
         let Some(code) = image.read(start, end - start) else {
            continue;
         };
         // The scan's wildcard is the ModRM byte: `cmp byte [reg+0x11], 0`.
         if code.get(1).is_none_or(|modrm| modrm & 0xF8 != 0x78) {
            continue;
         }
         let has = |head: &[u8], constant: &[u8]| {
            code.windows(head.len() + constant.len())
               .any(|window| window.starts_with(head) && window.ends_with(constant))
         };
         if !has(&DAYS_ADD, &EXPIRY)
            || !has(&NAG_CMP, &NAG)
            || !code.windows(STAMP.len()).any(|window| window == STAMP)
            || !code.windows(2).any(|window| window == [0x48, 0xF7])
         {
            continue;
         }
         found.push(BuildExpiry {
            state,
            tail: state + 6,
            len: 3,
         });
      }
   }
   found.sort_unstable_by_key(|found| found.state);
   found.dedup_by_key(|found| found.state);
   one("build expiry state", &found)
}

/// Whether a located or cached [`BuildExpiry`] still names the shipped entry
/// shape and its own non-expiring tail.
#[must_use]
pub fn build_expiry_ok(image: &Image<'_>, found: &BuildExpiry) -> bool {
   found.len == 3
      && found.tail == found.state + 6
      && image.is_function(found.state)
      && image.read(found.state, 9).is_some_and(|head| {
         head[0] == 0x80
            && head[1] & 0xF8 == 0x78
            && matches!(head[2], 0x11 | 0x12)
            && head[3] == 0
            && head[4..9] == [0x74, 0x03, 0x31, 0xC0, 0xC3]
      })
      && image.read(found.tail, found.len) == Some(&[0x31, 0xC0, 0xC3])
}

/// The two `SysV` caller shapes and the `Win64` one. 2498 reads the access flag
/// through a disp32 offset, which moves its call ten bytes into the match.
const SYSV_GATE: Pattern =
   Pattern::new("83 7F ?? 03 75 ?? 50 E8 ?? ?? ?? ?? 3C 02 0F 95 C0 48 83 C4 08 C3");
const SYSV_GATE_OUTLINED: Pattern =
   Pattern::new("83 BF ?? ?? ?? ?? 03 75 ?? 50 E8 ?? ?? ?? ?? 3C 02 0F 95 C0 48 83 C4 08 C3");
const WIN_GATE: Pattern =
   Pattern::new("83 79 ?? 03 75 0C E8 ?? ?? ?? ?? 3C 02 0F 95 C0 EB 02 31 C0");
const GATE_HEAD: usize = 25;

/// The function `ClientAccessGate` reads through, which the runtime makes
/// answer "no gate", and the caller that reads it.
pub fn access_gate_site(image: &Image<'_>) -> Found<(usize, usize)> {
   let (caller, call) = match Abi::of(image) {
      Abi::Win64 => (one("access gate caller", &image.scan(WIN_GATE))?, 6),
      Abi::SysV => {
         // Both shapes describe the same caller. Accept exactly one match
         // across them; two matches are ambiguous and fail closed.
         let mut callers = image.scan(SYSV_GATE);
         callers.extend(image.scan(SYSV_GATE_OUTLINED));
         callers.sort_unstable();
         callers.dedup();
         let caller = one("access gate caller", &callers)?;
         let head = image.read(caller, GATE_HEAD).unwrap_or_default();
         let call = if SYSV_GATE_OUTLINED.matches_at(head) { 10 } else { 7 };
         (caller, call)
      },
   };
   let target = rel32_target(image, caller + call + 1).ok_or("access gate call does not decode")?;
   if image.is_code(target) {
      Ok((caller, target))
   } else {
      Err(format!(
         "access gate call at {:#x} leaves the code",
         caller + call
      ))
   }
}

pub fn access_gate(image: &Image<'_>) -> Found<usize> {
   access_gate_site(image).map(|(_, target)| target)
}

/// Rechecks a cached caller site: the opcode bytes still match and its call
/// still lands on the cached target. This is O(1) instead of rescanning the
/// whole text segment on every start.
#[must_use]
pub fn access_gate_site_ok(image: &Image<'_>, caller: usize, target: usize) -> bool {
   if !image.is_code(caller) || !image.is_code(target) {
      return false;
   }
   let Some(head) = image.read(caller, GATE_HEAD) else {
      return false;
   };
   let call = if SYSV_GATE.matches_at(head) {
      7
   } else if SYSV_GATE_OUTLINED.matches_at(head) {
      10
   } else if WIN_GATE.matches_at(head) {
      6
   } else {
      return false;
   };
   rel32_target(image, caller + call + 1) == Some(target)
}

/// Phoenix's `getEmojiUnavailableReason`, `u8 f(&Emoji, &EmojiContext)`,
/// where 0xFF is usable and 2 premium locked.
#[derive(Clone, Copy, Debug)]
pub struct EmojiCheck {
   pub func:      usize,
   /// `EmojiContext.intention`, 3 (`CHAT`) for the message box.
   pub intention: usize,
}

/// The same leaf Android has, answering 3 for profiles first.
///
/// `movzx r, byte [ctx + intention]; mov al, 3; mov r2, r; or r2, 2;
/// cmp r2, 14; jne; ret`. The intention's offset is read back from the
/// `movzx`, which must address the context argument.
pub fn emoji_check(image: &Image<'_>) -> Found<EmojiCheck> {
   let abi = Abi::of(image);
   // And where the `movzx`'s ModRM sits.
   let (check, modrm) = match abi {
      Abi::Win64 => {
         (
            Pattern::new("44 0F B6 ?? ?? B0 03 45 89 ?? 41 83 ?? 02 41 83 ?? 0E 75 01 C3"),
            3,
         )
      },
      Abi::SysV => {
         (
            Pattern::new("0F B6 ?? ?? B0 03 89 ?? 83 ?? 02 83 ?? 0E 75 01 C3"),
            2,
         )
      },
   };
   let func = one("emoji check", &image.scan(check))?;
   let (context, _) = reg(abi.arg(1));
   match image.read(func + modrm, 2) {
      Some(&[modrm, disp]) if modrm & 0xC7 == 0x40 | context => {
         Ok(EmojiCheck {
            func,
            intention: usize::from(disp),
         })
      },
      _ => Err(format!("emoji check at {func:#x} reads no context byte")),
   }
}

/// Settings page 24's sidebar name, `Phoenix`, and its id,
/// `DESKTOP_PHOENIX`, both relabeled in place.
#[derive(Clone, Copy, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SettingsLabel {
   pub name: usize,
   pub id:   usize,
}

/// Page 24's label, from its one loader: `lea rax, [name]` with length 7,
/// then a load of the id. COFF builds keep the two as one literal,
/// `PhoenixDESKTOP_PHOENIX`; ELF builds place them apart.
pub fn settings_label_parts(image: &Image<'_>) -> Found<SettingsLabel> {
   const NAME: &[u8] = b"Phoenix";
   let ids = image.find_bytes(b"DESKTOP_PHOENIX");
   let mut found: Vec<(usize, usize)> = lea_refs_many(image, &ids)
      .into_iter()
      .flat_map(|(id, loads)| loads.into_iter().map(move |lea| (id, lea)))
      .filter_map(|(id, lea)| {
         let start = lea.checked_sub(0x30)?;
         let window = image.read(start, 0x30)?;
         let at = window
            .windows(3)
            .rposition(|w| w == lea_rip(Register::RAX))?;
         let name = rel32_target(image, start + at + 3)?;
         (image.read(name, NAME.len())? == NAME).then_some((name, id))
      })
      .collect();
   found.sort_unstable();
   found.dedup();
   let (name, id) = one("settings label loader", &found)?;
   Ok(SettingsLabel { name, id })
}

/// The `cmp <arg2>, 0xf` immediate in `is_page_visible`, which the runtime
/// lowers so page 24 is always shown.
pub fn settings_visibility(image: &Image<'_>) -> Found<usize> {
   // `movzx r1, <page>; mov al, 1; lea r2, [r1-9]; cmp r2, 0xf; ja ...`
   match Abi::of(image) {
      Abi::Win64 => {
         let guard = Pattern::new("0F B6 C9 B0 01 44 8D 41 F7 41 83 F8 0F 77");
         Ok(one("settings visibility guard", &image.scan(guard))? + 12)
      },
      Abi::SysV => {
         let guard = Pattern::new("40 0F B6 ?? B0 01 8D ?? F7 83 ?? 0F 77");
         let hits: Vec<usize> = image
            .scan(guard)
            .into_iter()
            .filter(|&at| {
               let Some(bytes) = image.read(at, 13) else {
                  return false;
               };
               // `movzx r1, dil` -> `lea r2, [r1 - 9]` -> `cmp r2, 0xf`.
               let (zx, lea, cmp) = (bytes[3], bytes[7], bytes[10]);
               let r1 = (zx >> 3) & 7;
               let r2 = (lea >> 3) & 7;
               zx & 0xC7 == 0xC7
                  && lea & 0xC7 == 0x40 | r1
                  && r1 != 4
                  && cmp == 0xF8 | r2
            })
            .collect();
         Ok(one("settings visibility guard", &hits)? + 11)
      },
   }
}

/// `host::section`, which renders a settings page, and where its state keeps
/// the active page.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Section {
   pub func:        usize,
   pub page_offset: usize,
}

pub fn settings_section(image: &Image<'_>) -> Found<Section> {
   /// `mov bl, [r15 + disp32]`, loading `self.active_page`.
   const ACTIVE_PAGE_LOAD: Pattern = Pattern::new("41 8A 9F ?? ?? ?? ??");
   let anchors = image.find_bytes(b"account-loading");
   let (name, anchor) = if anchors.is_empty() {
      (
         "set-devmode",
         one("set-devmode", &image.find_bytes(b"set-devmodeDeveloper Mode"))?,
      )
   } else {
      ("account-loading", one("account-loading", &anchors)?)
   };
   let lea = one(&format!("{name} load"), &lea_refs(image, anchor))?;
   let (func, _) = image
      .function_bounds(lea)
      .ok_or("settings section has no unwind entry")?;
   if !prologues(image).frame.at(image, func) {
      return Err("settings section prologue changed".to_owned());
   }
   let head = image
      .read(func, 0x160)
      .ok_or("settings section is unmapped")?;
   let page_offset = ACTIVE_PAGE_LOAD
      .find_in(head)
      .into_iter()
      .filter_map(|at| imm32(image, func + at + 3))
      .find(|disp| (0x100..=0x2000).contains(disp));
   let page_offset = page_offset.or_else(|| cmp_page_offset(head));
   let page_offset = page_offset.ok_or("settings section active page load not found")?;
   Ok(Section { func, page_offset })
}

/// Builds from 2383 compare the active page byte in place instead of loading
/// it into `bl` first: `cmp byte ptr [self + page], imm8`. The match is
/// restricted to the page offset range and the `cmp /7` opcode, so a stray
/// byte cannot win.
fn cmp_page_offset(head: &[u8]) -> Option<usize> {
   for at in 0..head.len().saturating_sub(7) {
      // `41 80 BF <disp32> <imm8>`: cmp byte ptr [r15 + page], imm8. The
      // same r15 self register the 2334 `mov bl, [r15 + page]` uses.
      let (Some(&rex), Some(&opcode), Some(&modrm)) =
         (head.get(at), head.get(at + 1), head.get(at + 2))
      else {
         continue;
      };
      if rex != 0x41 || opcode != 0x80 || modrm != 0xBF {
         continue;
      }
      let disp_at = at + 3;
      let Some(bytes) = head.get(disp_at..disp_at + 4) else {
         continue;
      };
      let Ok(bytes) = <[u8; 4]>::try_from(bytes) else {
         continue;
      };
      let disp = u32::from_le_bytes(bytes) as usize;
      if (0x100..=0x2000).contains(&disp) {
         return Some(disp);
      }
   }
   None
}

/// The id the DM list gives its pending friend requests badge.
pub const FRIENDS_BADGE: &[u8] = b"dm-friends-badge";
/// The id the DM list gives its message requests badge.
pub const MESSAGE_REQUESTS_BADGE: &[u8] = b"dm-message-requests-badge";

/// What draws Phoenix's pending friend and message request counts.
#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct PendingCounts {
   /// The DM list's row badge, `fn(out, id: &str, count: u32, _, _) -> out`,
   /// which draws [`FRIENDS_BADGE`] and [`MESSAGE_REQUESTS_BADGE`] only. Linux
   /// builds give each id its own copy of it.
   pub badges:          Vec<usize>,
   /// `u32 f(&RelationshipStore)`, the incoming friend and game friend
   /// requests the DM list's Friends row and the inbox's Friends tab show.
   pub friend_requests: usize,
}

/// The DM list draws both badges through one builder, each call just after the
/// `lea` of its id. The friends count comes from the call whose `eax` the
/// count argument was copied from.
pub fn pending_counts(image: &Image<'_>) -> Found<PendingCounts> {
   let (friends_call, badge) = badge_call(image, FRIENDS_BADGE)?;
   let (_, requests_badge) = badge_call(image, MESSAGE_REQUESTS_BADGE)?;
   let badges = if badge == requests_badge {
      vec![badge]
   } else if same_shape(image, badge, requests_badge) {
      vec![badge, requests_badge]
   } else {
      return Err(format!(
         "the DM badges are drawn by {badge:#x} and {requests_badge:#x}"
      ));
   };
   let friend_requests = count_source(image, friends_call)?;
   function_code(image, friend_requests, "friend requests count")?;
   if !counts_incoming(image, friend_requests) && split_requests(image, friend_requests).is_none() {
      return Err(format!(
         "friend requests count at {friend_requests:#x} compares no type with 3"
      ));
   }
   let found = PendingCounts {
      badges,
      friend_requests,
   };
   #[cfg(feature = "phoenix-2498")]
   if is_2498(image) && !pending_counts_ok(image, &found) {
      return Err("pending counts: 2498 argument registers do not match".to_owned());
   }
   if is_100825(image) && !pending_counts_ok(image, &found) {
      return Err("pending counts: 100825 argument registers do not match".to_owned());
   }
   Ok(found)
}

/// Recheck the entries, and on verified Linux builds the argument registers read
/// at each entry. The badges save the two `&str` registers and `ecx`; the
/// shared count reads the relationship map through `rdi`.
#[must_use]
pub fn pending_counts_ok(image: &Image<'_>, counts: &PendingCounts) -> bool {
   const BADGE_SYSV: Pattern = Pattern::new(
      "55 41 57 41 56 41 55 41 54 53 48 81 EC ?? ?? ?? ?? \
       4D 89 CD 4D 89 C6 49 89 D7 49 89 F4 48 89 FB 89 4C 24 ??",
   );
   const SPLIT_COUNT_ENTRY: Pattern = Pattern::new("53 48 81 EC ?? ?? ?? ?? 48 89 FB");
   let badges = counts.badges.as_slice();
   if !matches!(badges, [_] | [_, _])
      || !badges
         .iter()
         .all(|&badge| badge != counts.friend_requests && image.is_function(badge))
      || !image.is_function(counts.friend_requests)
   {
      return false;
   }
   #[cfg(feature = "phoenix-2498")]
   if is_2498(image) {
      const COUNT: Pattern = Pattern::new(
         "55 41 57 41 56 41 55 41 54 53 48 83 EC 18 \
          4C 8B B7 ?? ?? ?? ?? 4D 85 F6 48 89 7C 24 10",
      );
      return Abi::of(image) == Abi::SysV
         && image.pointer_width == 8
         && matches!(badges, [first, second] if first != second)
         && badges.iter().all(|&badge| {
            function_code(image, badge, "DM badge").is_ok_and(|code| BADGE_SYSV.matches_at(code))
         })
         && function_code(image, counts.friend_requests, "friend requests count")
            .is_ok_and(|code| COUNT.matches_at(code))
         && counts_incoming(image, counts.friend_requests);
   }
   if is_100825(image) {
      return Abi::of(image) == Abi::SysV
         && image.pointer_width == 8
         && matches!(badges, [first, second] if first != second)
         && badges.iter().all(|&badge| {
            function_code(image, badge, "DM badge").is_ok_and(|code| BADGE_SYSV.matches_at(code))
         })
         && function_code(image, counts.friend_requests, "friend requests count")
            .is_ok_and(|code| SPLIT_COUNT_ENTRY.matches_at(code))
         && split_requests(image, counts.friend_requests).is_some();
   }
   // Unknown builds fail closed: the basic shape checks above are not enough
   // to accept a cached entry for an image the recipes were not verified on.
   false
}

/// The mnemonic of `text`, without a `lock`, `rep` or `repne` prefix.
fn shape_word(text: &str) -> &str {
   text.strip_prefix("lock ")
      .or_else(|| text.strip_prefix("repne "))
      .or_else(|| text.strip_prefix("rep "))
      .unwrap_or(text)
      .split(' ')
      .next()
      .unwrap_or_default()
}

/// Whether `text` is a `ret`, including the `rep ret` and `ret imm16` forms.
fn is_ret(text: &str) -> bool {
   text == "ret" || text == "rep ret" || text.starts_with("ret ")
}

/// Whether `first` and `second` run the same instructions, whatever they
/// branch to or call. Each copy of a generic calls its own copies of others.
fn same_shape(image: &Image<'_>, first: usize, second: usize) -> bool {
   let shape = |func: usize| {
      function_code(image, func, "").map(|code| {
         phoenix_hook::x86::disasm(code, func, usize::MAX)
            .into_iter()
            .map(|line| {
               match line.target {
                  Some(_) => shape_word(&line.text).to_owned(),
                  None => line.text,
               }
            })
            .collect::<Vec<String>>()
      })
   };
   matches!((shape(first), shape(second)), (Ok(first), Ok(second)) if first == second)
}

/// `u32 f(&RelationshipStore)`, the number on the Home button.
///
/// Older builds inline the friend requests count except for the game friend
/// requests call. Build 2498 calls `friend_requests` with the original store.
pub fn home_count(image: &Image<'_>, friend_requests: usize) -> Found<usize> {
   #[cfg(feature = "phoenix-2498")]
   if is_2498(image) {
      return home_2498(image, friend_requests, false);
   }
   if let Some((regular, game)) = split_requests(image, friend_requests) {
      return home_split(image, friend_requests, regular, game, false);
   }
   let game_requests = game_requests(image, friend_requests)?;
   let counts = callers(image, game_requests)
      .into_iter()
      .filter(|&func| {
         func != friend_requests && !returns_badge(image, func) && counts_incoming(image, func)
      })
      .collect::<Vec<_>>();
   one("Home count", &counts)
}

/// `(state, count) f(&Store, _)`, a badge built from the friend requests.
///
/// State 2 is a count, state 1 an unread dot. On Linux the badge returns the
/// state in `eax` and count in `edx`.
pub fn home_badge(image: &Image<'_>, friend_requests: usize) -> Found<usize> {
   #[cfg(feature = "phoenix-2498")]
   if is_2498(image) {
      return home_2498(image, friend_requests, true);
   }
   if let Some((regular, game)) = split_requests(image, friend_requests) {
      return home_split(image, friend_requests, regular, game, true);
   }
   let game_requests = game_requests(image, friend_requests)?;
   let badges = callers(image, game_requests)
      .into_iter()
      .filter(|&func| func != friend_requests && returns_badge(image, func))
      .collect::<Vec<_>>();
   one("Home badge", &badges)
}

/// Selectors that inline the split regular/game tallies: each opens by calling
/// `regular` and `game`, then a third unread/DM selector, clamping to `u32::MAX`.
fn home_split(
   image: &Image<'_>,
   friend_requests: usize,
   regular: usize,
   game: usize,
   badge: bool,
) -> Found<usize> {
   let name = if badge { "Home badge" } else { "Home count" };
   let game_callers = callers(image, game);
   let found = callers(image, regular)
      .into_iter()
      .filter(|&func| {
         if func == friend_requests || !game_callers.contains(&func) {
            return false;
         }
         let calls = straight_calls(image, func);
         let [(_, c0), (_, c1), (_, c2)] = calls[..] else {
            return false;
         };
         if c0 != regular || c1 != game || c2 == regular || c2 == game {
            return false;
         }
         function_code(image, func, name).is_ok_and(|code| {
            code.windows(4).any(|w| w == [0xFF, 0xFF, 0xFF, 0xFF])
               && returns_split_badge(image, func) == badge
         })
      })
      .collect::<Vec<_>>();
   one(name, &found)
}

/// Both 2498 selectors save `rdi` in `rbx`, call the friend requests count
/// with that store, then saturating-add another count. The badge computes its
/// own second argument and sets state 2; memoized wrappers read extra incoming
/// arguments and do not have these entry shapes.
#[cfg(feature = "phoenix-2498")]
fn home_2498(image: &Image<'_>, friend_requests: usize, badge: bool) -> Found<usize> {
   if Abi::of(image) != Abi::SysV || image.pointer_width != 8 || !image.is_function(friend_requests) {
      return Err("Home selectors need a Linux x86_64 friend requests entry".to_owned());
   }
   let (name, shape, call) = if badge {
      (
         "Home badge",
         Pattern::new(
            "55 41 57 41 56 41 55 41 54 53 48 83 EC 18 48 89 FB \
             FF 15 ?? ?? ?? ?? 49 89 C6 48 89 DF FF 15 ?? ?? ?? ?? 89 C5 \
             48 89 DF 4C 89 F6 FF 15 ?? ?? ?? ?? 01 E8 BA FF FF FF FF \
             0F 43 D0 B8 02 00 00 00 85 D2",
         ),
         0x1d,
      )
   } else {
      (
         "Home count",
         Pattern::new(
            "55 53 50 48 89 FB FF 15 ?? ?? ?? ?? 89 C5 48 89 DF FF 15 ?? ?? ?? ?? \
             01 E8 B9 FF FF FF FF 0F 42 C1 48 83 C4 08 5B 5D C3",
         ),
         6,
      )
   };
   let found = callers(image, friend_requests)
      .into_iter()
      .filter(|&func| {
         function_code(image, func, name).is_ok_and(|code| {
            shape.matches_at(code)
               && code
                  .get(call..)
                  .and_then(|code| call_target(image, code, func + call))
                  .is_some_and(|(_, target)| target == friend_requests)
               && (!badge || returns_badge(image, func))
         })
      })
      .collect::<Vec<_>>();
   one(name, &found)
}

/// The Friends page's Pending tab label, packed with the other labels without
/// a NUL.
const PENDING_TAB: &[u8] = b"FRIENDS_SECTION_PENDING";

/// `fn(out: &mut [u64; N], &RelationshipStore) -> out`, where `N` is 8 on
/// older builds and 5 on 2498.
///
/// The Friends page badges its Pending tab with the incoming requests in
/// `out[1]`, and shows the tab while `out[1..=4]` adds up to more than 0. The
/// tally is the callee of the page which sorts relationships by type.
pub fn relationship_counts(image: &Image<'_>) -> Found<usize> {
   #[cfg(feature = "phoenix-2498")]
   let new_tally = is_2498(image) || is_100825(image);
   #[cfg(not(feature = "phoenix-2498"))]
   let new_tally = is_100825(image);
   let mut counts = image
      .find_bytes(PENDING_TAB)
      .into_iter()
      .flat_map(|at| lea_refs(image, at))
      .filter_map(|lea| image.function_bounds(lea))
      .flat_map(|(start, end)| {
         if new_tally {
            decoded_calls(image, start, end, usize::MAX)
         } else {
            calls_in(image, start, end - start)
         }
      })
      .map(|(_, callee)| callee)
      .collect::<Vec<_>>();
   counts.sort_unstable();
   counts.dedup();
   counts.retain(|&func| relationship_counts_ok(image, func));
   one("relationship counts", &counts)
}

/// Recheck the tally shape on a cache hit before hooking its return slot.
#[must_use]
pub fn relationship_counts_ok(image: &Image<'_>, func: usize) -> bool {
   if !image.is_function(func) {
      return false;
   }
   #[cfg(feature = "phoenix-2498")]
   if is_2498(image) {
      return tally_2498(image, func);
   }
   if is_100825(image) {
      return tally_100825(image, func);
   }
   sorts_relationships(image, func)
}

/// Whether `code` writes every qword in `0..words` of its `sret` argument (`rdi`).
fn fills_sret_words(code: &[u8], func: usize, words: usize) -> bool {
   const WORD: usize = size_of::<u64>();
   let slot = phoenix_hook::x86::arg_use(Abi::SysV, 0, code, func);
   slot.extent == words * WORD
      && (0..words).all(|word| {
         let offset = word * WORD;
         slot.stores.iter().any(|store| {
            store.size >= WORD
               && store.offset <= offset
               && store.offset + store.size >= offset + WORD
         })
      })
}

/// Whether `code` compares a `movzx` relationship type (`1`, `3`, `4`) within
/// `limit` bytes of `func`.
fn sorts_game_types(code: &[u8], func: usize, limit: usize) -> bool {
   phoenix_hook::x86::disasm(code, func, limit)
      .windows(7)
      .any(|lines| {
         lines[0].text.starts_with("movzx eax,byte ptr [")
            && lines[1].text == "cmp eax,1"
            && lines[2].text.starts_with("je ")
            && lines[3].text == "cmp eax,3"
            && lines[4].text.starts_with("je ")
            && lines[5].text == "cmp eax,4"
            && lines[6].text.starts_with("jne ")
      })
}

/// The 100825 tally calls the regular-relationship tally first, then walks the
/// game relationships inline (`1`, `3`, `4`) and fills all 8 qwords of `sret`.
fn tally_100825(image: &Image<'_>, func: usize) -> bool {
   const ENTRY: Pattern = Pattern::new(
      "55 41 57 41 56 41 55 41 54 53 48 81 EC ?? ?? ?? ?? 49 89 F5 49 89 FE",
   );
   if Abi::of(image) != Abi::SysV || image.pointer_width != 8 {
      return false;
   }
   let Ok(code) = function_code(image, func, "relationship tally") else {
      return false;
   };
   if !ENTRY.matches_at(code) || !sorts_game_types(code, func, usize::MAX) {
      return false;
   }
   let calls = decoded_calls(image, func, func + code.len().min(0x40), usize::MAX);
   let Some(&(_, regular)) = calls.first() else {
      return false;
   };
   sorts_relationships(image, regular) && fills_sret_words(code, func, 8)
}

/// The 2498 tally branches on types 3 and 4 instead of using a jump table.
/// Its hidden return pointer is spilled and restored before it fills five
/// qwords. Check the stores through that pointer, not unrelated frame stores.
#[cfg(feature = "phoenix-2498")]
fn tally_2498(image: &Image<'_>, func: usize) -> bool {
   // After the frame setup, save the store from `rsi` and the slot from `rdi`.
   const ENTRY: Pattern = Pattern::new(
      "55 41 57 41 56 41 55 41 54 53 48 81 EC ?? ?? ?? ?? 48 89 F3 49 89 FE",
   );
   if Abi::of(image) != Abi::SysV || image.pointer_width != 8 {
      return false;
   }
   let Ok(code) = function_code(image, func, "relationship tally") else {
      return false;
   };
   if !ENTRY.matches_at(code) {
      return false;
   }
   let sorts = phoenix_hook::x86::disasm(code, func, usize::MAX)
      .windows(4)
      .any(|lines| {
         lines[0].text == "cmp eax,3"
            && lines[1].text.starts_with("je ")
            && lines[2].text == "cmp eax,4"
            && lines[3].text.starts_with("jne ")
      });
   sorts && fills_sret_words(code, func, 5)
}

/// Whether `func` switches on a relationship type, 1 to 4, through a jump
/// table: `dec r; cmp r,3; ja`.
fn sorts_relationships(image: &Image<'_>, func: usize) -> bool {
   function_code(image, func, "").is_ok_and(|code| {
      phoenix_hook::x86::disasm(code, func, usize::MAX)
         .windows(3)
         .any(|lines| {
            lines[0].text.strip_prefix("dec ").is_some_and(|reg| {
               lines[1].text == format!("cmp {reg},3") && lines[2].text.starts_with("ja ")
            })
         })
   })
}

/// The one call `friend_requests` makes, which counts the game friend requests.
fn game_requests(image: &Image<'_>, friend_requests: usize) -> Found<usize> {
   let calls = straight_calls(image, friend_requests);
   let [(_, game_requests)] = calls[..] else {
      return Err(format!(
         "friend requests count at {friend_requests:#x} makes {} calls, not 1",
         calls.len()
      ));
   };
   Ok(game_requests)
}

/// Whether `func` splits incoming friend requests into `(regular_tally,
/// game_tally)` and clamps their sum to `u32::MAX`.
fn split_requests(image: &Image<'_>, func: usize) -> Option<(usize, usize)> {
   let code = function_code(image, func, "").ok()?;
   if code.len() > 0x80 || !code.windows(4).any(|w| w == [0xFF, 0xFF, 0xFF, 0xFF]) {
      return None;
   }
   let calls = straight_calls(image, func);
   let [(_, regular), (_, game)] = calls[..] else {
      return None;
   };
   let game_ok = function_code(image, game, "")
      .is_ok_and(|game_code| sorts_game_types(game_code, game, 0xC0));
   (regular != game && sorts_relationships(image, regular) && game_ok).then_some((regular, game))
}

/// Whether a split-tally selector returns badge state 2 in `eax` with `edx`
/// tested before jumping to the unread path.
fn returns_split_badge(image: &Image<'_>, func: usize) -> bool {
   let Ok(code) = function_code(image, func, "") else {
      return false;
   };
   let lines = phoenix_hook::x86::disasm(code, func, usize::MAX);
   returns_split_badge_lines(&lines)
}

fn returns_split_badge_lines(lines: &[phoenix_hook::x86::Line]) -> bool {
   let Some(ret) = lines.iter().position(|line| is_ret(&line.text)) else {
      return false;
   };
   lines[..ret].windows(3).any(|w| {
      w[0].text == "mov eax,2" && w[1].text == "test edx,edx" && w[2].text.starts_with("je ")
   })
}

/// Whether `func` compares a relationship type with 3, an incoming request, as
/// it opens.
fn counts_incoming(image: &Image<'_>, func: usize) -> bool {
   function_code(image, func, "").is_ok_and(|code| {
      phoenix_hook::x86::disasm(code, func, 0x80)
         .iter()
         .any(|line| line.text.starts_with("cmp byte ptr [") && line.text.ends_with("],3"))
   })
}

/// Whether `func` can answer state 2 in `eax` and sets `edx` just before its
/// epilogue.
fn returns_badge(image: &Image<'_>, func: usize) -> bool {
   let Ok(code) = function_code(image, func, "") else {
      return false;
   };
   let lines = phoenix_hook::x86::disasm(code, func, usize::MAX);
   let Some(ret) = lines.iter().position(|line| is_ret(&line.text)) else {
      return false;
   };
   let body = &lines[..ret];
   let sets_count = body
      .iter()
      .rev()
      .find(|line| !line.text.starts_with("pop ") && !line.text.starts_with("add rsp,"))
      .is_some_and(|line| line.text.starts_with("mov edx,"));
   sets_count && body.iter().any(|line| line.text == "mov eax,2")
}

/// The one `lea` of the UI id `id`.
fn id_lea(image: &Image<'_>, id: &[u8]) -> Found<usize> {
   // The ids are packed back to back without a NUL, so `literal` misses them.
   let leas = image
      .find_bytes(id)
      .into_iter()
      .flat_map(|at| lea_refs(image, at))
      .collect::<Vec<_>>();
   one(&format!("{} lea", String::from_utf8_lossy(id)), &leas)
}

/// The site and callee of the `call` that draws the badge with id `id`, the
/// first after the `lea` of the id.
fn badge_call(image: &Image<'_>, id: &[u8]) -> Found<(usize, usize)> {
   let lea = id_lea(image, id)?;
   calls_in(image, lea, 0x40).first().copied().ok_or_else(|| {
      format!(
         "no call follows the {} lea at {lea:#x}",
         String::from_utf8_lossy(id)
      )
   })
}

/// Follows the count argument of the `call` at `site` back through register
/// copies to the call that returned it in `eax`.
fn count_source(image: &Image<'_>, site: usize) -> Found<usize> {
   let func = image
      .function_containing(site)
      .ok_or_else(|| format!("badge call at {site:#x} is in no function"))?;
   let code = image
      .read(func, site - func)
      .ok_or_else(|| format!("DM list at {func:#x} is unmapped"))?;
   let lines = phoenix_hook::x86::disasm(code, func, usize::MAX);
   let mut reg = reg32_name(Abi::of(image).arg(3));
   for (at, line) in lines.iter().enumerate().rev() {
      let Some(source) = line.text.strip_prefix(&format!("mov {reg},")) else {
         continue;
      };
      if source != "eax" {
         if source.contains('[') {
            return Err(format!(
               "the friends badge count is loaded from memory at {:#x}",
               line.addr
            ));
         }
         source.clone_into(&mut reg);
         continue;
      }
      // Win64 pads calls that can unwind with a `nop`.
      let before = lines[..at].iter().rev().find(|prev| prev.text != "nop");
      return match before {
         Some(call) if call.text.starts_with("call ") => {
            call_target(image, &code[call.addr - func..], call.addr)
               .map(|(_, target)| target)
               .ok_or_else(|| format!("call at {:#x} has no target", call.addr))
         },
         _ => Err(format!("{reg} at {:#x} is no call's result", line.addr)),
      };
   }
   Err(format!("the badge call at {site:#x} has no count source"))
}

/// A register as `disasm` prints it, like `r8`.
fn reg_name(register: Register) -> String {
   phoenix_hook::x86::register_name(register)
      .map_or_else(|| format!("r{}", register as u16), str::to_owned)
}

/// The 32-bit name of a 64-bit general register, as the disassembly prints it.
fn reg32_name(register: Register) -> String {
   let name = reg_name(register);
   match name.strip_prefix('r') {
      Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => format!("{name}d"),
      Some(rest) => format!("e{rest}"),
      None => name,
   }
}

/// The `jmp [rip]` and 8-byte target [`Image::hook_entry`] writes.
const ENTRY_JUMP_LEN: usize = phoenix_hook::image::ABSOLUTE_JUMP_LEN;

/// The whole instructions opening `func` that an absolute jump covers, for a
/// hook on a function no fixed prologue describes.
pub fn entry_prologue(image: &Image<'_>, func: usize) -> Found<Prologue> {
   let head = image
      .read(func, 32)
      .ok_or_else(|| format!("{func:#x} is unmapped"))?;
   let mut len = 0;
   for line in phoenix_hook::x86::disasm(head, func, head.len()) {
      len += line.len;
      if len < ENTRY_JUMP_LEN {
         continue;
      }
      if !phoenix_hook::x86::relocatable(&head[..len], func) {
         return Err(format!("{func:#x} opens with code that cannot move"));
      }
      let hex = head[..len]
         .iter()
         .map(|byte| format!("{byte:02X}"))
         .collect::<Vec<_>>()
         .join(" ");
      let pattern = Pattern::leak(hex).ok_or("prologue bytes make no pattern")?;
      return Ok(Prologue { pattern, len });
   }
   Err(format!("{func:#x} opens with less than a jump's bytes"))
}

/// A function pointer and the RIP-relative displacement field that found it.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct HookSlot {
   pub address: usize,
   reference:   usize,
}

impl HookSlot {
   /// Recheck a saved slot without scanning the executable again.
   #[must_use]
   pub fn matches(self, image: &Image<'_>, func: usize) -> bool {
      self.address.is_multiple_of(image.pointer_width)
         && !image.is_code(self.address)
         && image.read_usize(self.address) == Some(func)
         && image.is_code(self.reference)
         && rel32_target(image, self.reference) == Some(self.address)
   }
}

/// How the runtime sends a function's calls to a detour.
#[derive(Clone, Debug)]
pub enum HookPoint {
   /// Its opening instructions move to a trampoline.
   Entry(Prologue),
   /// Its opening cannot move, and code only reaches it through these slots.
   /// The function itself stays callable as the original.
   Slots(Vec<HookSlot>),
}

/// [`entry_prologue`], or else the slots every call to `func` reads.
pub fn hook_point(image: &Image<'_>, func: usize) -> Found<HookPoint> {
   match entry_prologue(image, func) {
      Ok(prologue) => Ok(HookPoint::Entry(prologue)),
      Err(entry) => hook_slots(image, func)
         .map(HookPoint::Slots)
         .map_err(|err| format!("{entry}: {err}")),
   }
}

/// Find the indirect hook when the function's prologue cannot be relocated.
pub fn hook_slots(image: &Image<'_>, func: usize) -> Found<Vec<HookSlot>> {
   if !image.rip_refs(func..func + 1).is_empty() {
      return Err("code references the function directly".to_owned());
   }
   let slots = image
      .pointers_to(func)
      .into_iter()
      .filter_map(|address| {
         let &(reference, _) = image.rip_refs(address..address + 1).first()?;
         Some(HookSlot { address, reference })
      })
      .collect::<Vec<_>>();
   if slots.is_empty() {
      return Err("no code reads a pointer to the function".to_owned());
   }
   Ok(slots)
}

/// The branch that skips looking up `vapostproc` for a clip pipeline, and the
/// bytes that make it unconditional.
#[derive(Clone, Copy, Debug)]
pub struct VaScalerSkip {
   pub at:    usize,
   pub patch: &'static [u8],
}

/// The `jne` before the `vapostproc` lookup that jumps where a failed lookup
/// goes.
///
/// With Mesa's radeonsi, `vapostproc` fails every frame after the first with
/// `vaBeginPicture: invalid VASurfaceID` (build 2233), freezing the clip.
pub fn va_scaler_lookup(image: &Image<'_>) -> Found<VaScalerSkip> {
   if Abi::of(image) != Abi::SysV {
      return Err("the VA scaler lookup is decoded on Linux builds only".to_owned());
   }
   let skips = image
      .find_bytes(b"\0vapostproc\0")
      .into_iter()
      .flat_map(|text| lea_refs(image, text + 1))
      .filter_map(|lea| {
         let (start, end) = image.function_bounds(lea)?;
         let lines = phoenix_hook::x86::disasm(image.read(start, end - start)?, start, usize::MAX);
         let at = lines.iter().position(|line| line.addr == lea)?;
         let skip = lines[at.saturating_sub(4)..at]
            .iter()
            .rfind(|line| line.text.starts_with("jne "))?;
         let fails = lines[at..lines.len().min(at + 6)]
            .iter()
            .find(|line| line.text.starts_with("je "))?;
         if skip.target.is_none() || skip.target != fails.target {
            return None;
         }
         // `jne rel8` becomes `jmp rel8`, `jne rel32` a `nop` and `jmp rel32`.
         let patch: &'static [u8] = match image.read(skip.addr, 2)? {
            [0x75, _] => &[0xEB],
            [0x0F, 0x85] => &[0x90, 0xE9],
            _ => return None,
         };
         Some(VaScalerSkip {
            at: skip.addr,
            patch,
         })
      })
      .collect::<Vec<_>>();
   one("VA scaler lookup", &skips)
}

/// Discord's own GPUI and Mana builders the settings page calls.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Gpui {
   /// The `Location` `div_new` takes, a static in `.rdata`.
   pub caller_loc:       usize,
   /// The call instruction that receives the Location and the `lea` that
   /// loads it. A cached entry rechecks this edge before use.
   pub div_new_call:     usize,
   pub caller_loc_lea:   usize,
   pub div_new:          usize,
   pub div_flex:         usize,
   pub div_flex_col:     usize,
   pub div_style_mut:    usize,
   pub div_child_div:    usize,
   pub div_into_any:     usize,
   /// Only `sigscan` prints these; the runtime hooks do not read them.
   #[cfg(feature = "sigscan")]
   pub div_push_any:     Option<usize>,
   #[cfg(feature = "sigscan")]
   pub str_into_any:     Option<usize>,
   pub text_block:       usize,
   pub switch_new:       usize,
   pub switch_into_div:  usize,
   pub alloc_or_oom:     usize,
   /// Discord's `Switch` setters, which the layout is read from.
   pub switch_label:     usize,
   pub switch_desc:      usize,
   pub switch_on_change: usize,
   /// The `TesterUpdates` button calls are diagnostic-only, too.
   #[cfg(feature = "sigscan")]
   pub button_new:       usize,
   #[cfg(feature = "sigscan")]
   pub action_row:       usize,
   #[cfg(feature = "sigscan")]
   pub button_on_click:  usize,
}

/// The builders, from the Developer Mode row and the `TesterUpdates`
/// sign-in button, which call them in a known order.
#[expect(clippy::too_many_lines, reason = "one block per builder call site")]
pub fn gpui(image: &Image<'_>) -> Found<Gpui> {
   let dev = one(
      "set-devmode",
      &image.find_bytes(b"set-devmodeDeveloper Mode"),
   )?;
   let lea_dev = one("set-devmode load", &lea_refs(image, dev))?;
   let (page_start, page_end) = image
      .function_bounds(lea_dev)
      .ok_or("Developer Mode page has no bounds")?;
   let page_len = page_end.min(lea_dev + 0x240) - page_start;
   let page = image
      .read(page_start, page_len)
      .ok_or("Developer Mode page is unmapped")?;
   // Decode from the entry: in 2498 the byte window before the anchor also
   // contains a call-shaped operand inside an earlier instruction.
   let page = disasm(page, page_start, usize::MAX);
   let (before_dev, after_dev) = page.split_at(page.partition_point(|line| line.addr < lea_dev));
   if after_dev.first().is_none_or(|line| line.addr != lea_dev) {
      return Err("set-devmode load is not on an instruction boundary".to_owned());
   }
   let (div_new_at, div_new, caller_loc, caller_loc_lea) = div_new_before(image, before_dev)?;
   let div_new_call = before_dev[div_new_at].addr;
   let mut flex_calls = before_dev[div_new_at + 1..]
      .iter()
      .filter_map(|line| gpui_call(image, line));
   let div_flex = flex_calls.next().ok_or("Div::flex not found after Div::new")?;
   let div_flex_col = flex_calls.next().ok_or("Div::flex_col not found after Div::flex")?;
   let after_dev = after_dev.iter().filter_map(|line| gpui_call(image, line)).collect::<Vec<_>>();
   let [switch_new, _, switch_label, _, _, switch_desc, _, switch_on_change, switch_into_div, ..] = after_dev[..] else {
      return Err(format!("Developer Mode row has only {} calls after its anchor", after_dev.len()));
   };
   let (_, on_change_end) = image
      .function_bounds(switch_on_change)
      .ok_or("Switch::on_change has no bounds")?;
   let alloc_or_oom = *gpui_calls(image, switch_on_change, on_change_end.min(switch_on_change + 0x50))
      .first()
      .ok_or("alloc_or_oom not found in Switch::on_change")?;

   let tester_btns = literal(image, b"tester-updates-sign-in");
   let (btn_name, btn) = if tester_btns.is_empty() {
      (
         "phoenix-updates-sign-out",
         one(
            "tester-updates-sign-in",
            &literal(image, b"phoenix-updates-sign-out"),
         )?,
      )
   } else {
      ("tester-updates-sign-in", one("tester-updates-sign-in", &tester_btns)?)
   };
   let lea_btn = one(&format!("{btn_name} load"), &lea_refs(image, btn))?;
   let (_, btn_end) = image.function_bounds(lea_btn).ok_or("TesterUpdates page has no bounds")?;
   let after_btn = gpui_calls(image, lea_btn, btn_end.min(lea_btn + 0x1D0));
   // `ActionRow` is the callee that opens with `div_new` and `flex`.
   let (row_at, ar_calls) = after_btn
      .iter()
      .enumerate()
      .skip(1)
      .find_map(|(at, &callee)| {
         let (start, end) = image.function_bounds(callee)?;
         let calls = gpui_calls(image, start, end);
         (calls.first() == Some(&div_new) && calls.iter().take(4).any(|&callee| callee == div_flex))
            .then_some((at, calls))
      })
      .ok_or("ActionRow no longer calls div_new and flex first")?;
   #[cfg(feature = "sigscan")]
   let button_on_click = after_btn[1..row_at]
      .iter()
      .copied()
      .rfind(|&callee| {
         // The button stores an Rc callback and returns a copy. Nearby
         // temporary drops do not have the same shape.
         function_code(image, callee, "Button::on_click")
            .ok()
            .and_then(rc_store)
            .is_some_and(|(field, size)| size.is_some_and(|bytes| field.saturating_add(16) <= bytes))
      })
      .ok_or("Button::on_click Rc store not found before ActionRow")?;
   let div_into_any = *after_btn
      .get(row_at + 1)
      .ok_or("Div::into_any_element not found after ActionRow")?;
   // Two blocks, a `div_new` each, that end in `div_child_div`. The first
   // builds its text column three calls before that.
   let second = ar_calls[1..]
      .iter()
      .position(|&callee| callee == div_new)
      .ok_or("ActionRow builds one Div")?
      + 1;
   let div_child_div = ar_calls[second - 1];
   let _last_child = ar_calls
      .iter()
      .rposition(|&callee| callee == div_child_div)
      .filter(|&at| at > second + 1 && second >= 4)
      .ok_or("ActionRow no longer adds its children with div_child_div")?;
   let text_block = ar_calls[second - 4];
   // Every style setter fetches the style first, so `div_style_mut` is the
   // first call most of the row's setters make.
   let mut firsts: HashMap<usize, usize> = HashMap::new();
   for &callee in &ar_calls[..second] {
      if let Some((start, end)) = image.function_bounds(callee)
         && let Some(&first) = gpui_calls(image, start, end.min(start + 0x40)).first()
      {
         *firsts.entry(first).or_default() += 1;
      }
   }
   let mut ranked: Vec<(usize, usize)> = firsts
      .into_iter()
      .filter(|&(first, count)| first != div_new && count >= 2)
      .map(|(first, count)| (count, first))
      .collect();
   ranked.sort_unstable_by(|a, b| b.cmp(a));
   let div_style_mut = clear_winner("div_style_mut", &ranked, 2)?;

   // `SmallVec::<[AnyElement; 2]>::push` takes the parent's children field as
   // its first argument, whichever call position it holds. Build 2334 puts it
   // second; build 2383 copies the child first, so the position moved.
   #[cfg(feature = "sigscan")]
   let (child_start, child_end) =
      image.function_bounds(div_child_div).ok_or("div_child_div has no bounds")?;
   #[cfg(feature = "sigscan")]
   let child_code = image
      .read(child_start, child_end - child_start)
      .ok_or("div_child_div is unreadable")?;
   #[cfg(feature = "sigscan")]
   let child_calls = calls_in(image, child_start, child_end - child_start);
   #[cfg(feature = "sigscan")]
   let div_push_any = parent_children_push(child_code, child_start, &child_calls, Abi::of(image));
   // `SharedString::into_any_element` drops the `SharedString` it moved:
   // `cmp r8, 0xff; je ..; cmp r8, 0x19`, on whichever register the compiler
   // loaded the tag into. Build 2383 reaches it through a sibling that pushes
   // onto the same children list, so the search falls back to the functions
   // around `div_child_div` that call the push primitive.
   #[cfg(feature = "sigscan")]
   let tag_checks: Vec<(Vec<u8>, Vec<u8>)> = [
      Register::RAX,
      Register::RCX,
      Register::RDX,
      Register::RBX,
      Register::RSI,
      Register::RDI,
      Register::R8,
      Register::R9,
      Register::R10,
      Register::R11,
      Register::R12,
      Register::R13,
      Register::R14,
      Register::R15,
   ]
   .into_iter()
   .map(|register| (cmp_byte(register, 0xFF), cmp_byte(register, 0x19)))
   .collect();
   #[cfg(feature = "sigscan")]
   let drops_string = |target: usize| {
      image.read(target, 0x100).is_some_and(|body| {
         tag_checks.iter().any(|(none, arc)| {
            body
               .windows(2 * none.len() + 2)
               .any(|w| w.starts_with(none) && w.ends_with(arc))
         })
      })
   };
   #[cfg(feature = "sigscan")]
   let str_into_any = sibling_str_into_any(image, div_child_div, div_push_any, &drops_string)
      .or_else(|| {
         calls_in(image, div_child_div, 0x400)
            .into_iter()
            .map(|(_, target)| target)
            .find(|&target| drops_string(target))
      });

   Ok(Gpui {
      caller_loc,
      div_new_call,
      caller_loc_lea,
      div_new,
      div_flex,
      div_flex_col,
      div_style_mut,
      div_child_div,
      div_into_any,
      #[cfg(feature = "sigscan")]
      div_push_any,
      #[cfg(feature = "sigscan")]
      str_into_any,
      text_block,
      switch_new,
      switch_into_div,
      alloc_or_oom,
      switch_label,
      switch_desc,
      switch_on_change,
      #[cfg(feature = "sigscan")]
      button_new: after_btn[0],
      #[cfg(feature = "sigscan")]
      action_row: after_btn[row_at],
      #[cfg(feature = "sigscan")]
      button_on_click,
   })
}

/// The child push, as the call whose last first-argument write is a
/// `lea arg0, [parent + offset]`.
///
/// Build 2334 puts the push second in `div_child_div`. Build 2383 opens the
/// same function with a `memcpy`, so a fixed call position points at
/// `Div::into_any_element` instead. The parent's children field is the only
/// first argument set by an address into another object rather than by a
/// stack slot, a moved register or a constant.
#[cfg(feature = "sigscan")]
fn parent_children_push(
   code: &[u8],
   start: usize,
   calls: &[(usize, usize)],
   abi: Abi,
) -> Option<usize> {
   let register = abi.arg(0);
   let name = format!("{register:?}").to_ascii_lowercase();
   let lines = disasm(code, start, usize::MAX);
   let mut next_call = 0;
   let mut last_write: Option<usize> = None;
   for (index, line) in lines.iter().enumerate() {
      // `calls_in` scans every byte, so it can report a site inside another
      // instruction that the linear disassembly never reaches. Skip such a
      // site instead of letting it stall every later call.
      while next_call < calls.len() && calls[next_call].0 < line.addr {
         next_call += 1;
      }
      if next_call < calls.len() && line.addr == calls[next_call].0 {
         if let Some(write) = last_write {
            let write = &lines[write];
            let at = write.addr.checked_sub(start)?;
            let site = calls[next_call].0;
            let opcode = site
               .checked_sub(start)
               .and_then(|at| code.get(at))
               .copied();
            // A direct `call rel32`, or an indirect GOT call that `calls_in`
            // has already resolved to the target.
            let call = matches!(opcode, Some(0xE8 | 0xFF));
            if call
               && code
                  .get(at..)
                  .and_then(|bytes| lea_disp(bytes, register))
                  .is_some_and(|disp| disp > 0)
            {
               return Some(calls[next_call].1);
            }
         }
         // A call clobbers the volatile argument register.
         last_write = None;
         next_call += 1;
         continue;
      }
      if line.text.split_whitespace().next() == Some("call") {
         last_write = None;
         continue;
      }
      if writes_argument(line, &name) {
         last_write = Some(index);
      }
   }
   None
}

/// Whether the instruction's destination is `name` or one of its 32-, 16- or
/// 8-bit aliases. Loads (`push`, `cmp`, `test`) and branches never write it.
#[cfg(feature = "sigscan")]
fn writes_argument(line: &Line, name: &str) -> bool {
   let Some((mnemonic, rest)) = line.text.split_once(' ') else {
      return false;
   };
   if matches!(
      mnemonic,
      "cmp"
         | "test"
         | "push"
         | "call"
         | "jmp"
         | "je"
         | "jne"
         | "jz"
         | "jnz"
         | "ja"
         | "jb"
         | "jae"
         | "jbe"
         | "jg"
         | "jl"
         | "jge"
         | "jle"
         | "bt"
         | "nop"
         | "int3"
         | "ret"
         | "leave"
         | "ud2"
   ) {
      return false;
   }
   let destination = rest.split(',').next().unwrap_or_default().trim();
   let destination = destination.rsplit(' ').next().unwrap_or(destination);
   destination.eq_ignore_ascii_case(name)
      || match name {
         "rdi" => matches_any(destination, &["edi", "di", "dil"]),
         "rsi" => matches_any(destination, &["esi", "si", "sil"]),
         "rdx" => matches_any(destination, &["edx", "dx", "dl"]),
         "rcx" => matches_any(destination, &["ecx", "cx", "cl"]),
         "r8" => matches_any(destination, &["r8d", "r8w", "r8b"]),
         "r9" => matches_any(destination, &["r9d", "r9w", "r9b"]),
         _ => false,
      }
}

#[cfg(feature = "sigscan")]
fn matches_any(value: &str, names: &[&str]) -> bool {
   names.iter().any(|name| value.eq_ignore_ascii_case(name))
}

/// `SharedString::into_any_element` as a sibling of `div_child_div` that
/// pushes onto the same children list.
///
/// Build 2383 puts an unwind funclet between the two, so the callee is not
/// reachable from `div_child_div`'s own call list. The sibling's string-dropping
/// callee is the same `cmp 0xff` / `cmp 0x19` shape.
#[cfg(feature = "sigscan")]
fn sibling_str_into_any(
   image: &Image<'_>,
   div_child_div: usize,
   push: Option<usize>,
   drops_string: &impl Fn(usize) -> bool,
) -> Option<usize> {
   let push = push?;
   let (start, end) = image.function_bounds(div_child_div)?;
   let (segment_start, segment_end) = image
      .segments
      .iter()
      .find(|segment| {
         start >= segment.addr && start < segment.addr.saturating_add(segment.bytes.len())
      })
      .map_or((start, end), |segment| {
         (
            segment.addr,
            segment.addr.saturating_add(segment.bytes.len()),
         )
      });
   // Builds from 2383 put the string conversion in a sibling farther away,
   // so the scan covers the whole segment.
   let window = 0x0040_0000;
   let from = segment_start.max(start.saturating_sub(window));
   let to = segment_end.min(end.saturating_add(window));
   if to <= from {
      return None;
   }
   // Sort by distance from `div_child_div`; a set would make the choice depend
   // on the random hash seed when several neighbours pass the shape check.
   let mut callers: Vec<(usize, usize)> = Vec::new();
   if let Some(segment) = image.segments.iter().find(|segment| {
      start >= segment.addr && start < segment.addr.saturating_add(segment.bytes.len())
   }) {
      for pos in memchr::memchr_iter(0xE8, &segment.bytes)
         .chain(memchr::memchr_iter(0xFF, &segment.bytes))
      {
         let site = segment.addr + pos;
         let Some((_, target)) = call_target(image, &segment.bytes[pos..], site) else {
            continue;
         };
         if target != push {
            continue;
         }
         if let Some((caller, _)) = image.function_bounds(site)
            && caller != div_child_div
         {
            callers.push((caller.abs_diff(div_child_div), caller));
         }
      }
   }
   callers.sort_unstable();
   callers.dedup_by_key(|&mut (_, caller)| caller);
   let child_callees: HashSet<usize> = calls_in(image, start, end - start)
      .into_iter()
      .map(|(_, target)| target)
      .collect();
   for (_, caller) in callers {
      let Some((caller_start, caller_end)) = image.function_bounds(caller) else {
         continue;
      };
      let len = (caller_end - caller_start).min(0x1000);
      for (_, callee) in calls_in(image, caller_start, len) {
         if callee == push || child_callees.contains(&callee) {
            continue;
         }
         if drops_string(callee) {
            return Some(callee);
         }
      }
   }
   None
}

/// A decoded GPUI call must target a function entry, not an overlapping
/// instruction or a local branch target.
fn gpui_call(image: &Image<'_>, line: &Line) -> Option<usize> {
   let (_, callee) = call_target(image, image.read(line.addr, line.len)?, line.addr)?;
   (image.is_code(callee) && image.is_function(callee)).then_some(callee)
}

fn gpui_calls(image: &Image<'_>, start: usize, end: usize) -> Vec<usize> {
   decoded_calls(image, start, end, usize::MAX)
      .into_iter()
      .map(|(_, callee)| callee)
      .filter(|&callee| image.is_code(callee) && image.is_function(callee))
      .collect()
}

/// The nearest call before the row anchor that takes a `#[track_caller]`
/// `Location`. Only look at loads after the preceding call, even if it is
/// indirect and its target is unknown.
fn div_new_before(image: &Image<'_>, before: &[Line]) -> Found<(usize, usize, usize, usize)> {
   before
      .iter()
      .enumerate()
      .rev()
      .find_map(|(index, line)| {
         let callee = gpui_call(image, line)?;
         let (lea, location) = before[..index]
            .iter()
            .rev()
            .take_while(|line| !line.text.starts_with("call "))
            .filter(|line| line.text.starts_with("lea "))
            .find_map(|line| Some((line.addr, caller_location(image, line.target?)?)))?;
         Some((index, callee, location, lea))
      })
      .ok_or_else(|| "div_new Location not found".to_owned())
}

/// Rechecks the `div_new` call edge from a cached builder set: the call still
/// targets `div_new`, and the `lea` before it still loads the cached Location.
#[must_use]
pub fn gpui_site_ok(
   image: &Image<'_>,
   call: usize,
   target: usize,
   lea: usize,
   location: usize,
) -> bool {
   if !image.is_code(call) || !image.is_code(target) || !image.is_code(lea) {
      return false;
   }
   let Some((_, callee)) = image.read(call, 16).and_then(|code| call_target(image, code, call))
   else {
      return false;
   };
   if callee != target {
      return false;
   }
   let Some(code) = image.read(lea, 15) else {
      return false;
   };
   phoenix_hook::x86::disasm(code, lea, 1)
      .first()
      .is_some_and(|line| line.text.starts_with("lea ") && line.target == Some(location))
}

/// A Rust `Location` is a `&str` followed by a line and column. The path
/// and its length distinguish it from switch tables and vtables.
fn caller_location(image: &Image<'_>, at: usize) -> Option<usize> {
   if image.pointer_width != 8 || !at.is_multiple_of(8) || image.is_code(at) {
      return None;
   }
   let record = image.read(at, 24)?;
   let path_addr = usize::from_le_bytes(record[..8].try_into().ok()?);
   let len = usize::from_le_bytes(record[8..16].try_into().ok()?);
   let line = u32::from_le_bytes(record[16..20].try_into().ok()?);
   let column = u32::from_le_bytes(record[20..].try_into().ok()?);
   if !(4..=4096).contains(&len) || !(1..1_000_000).contains(&line) || !(1..1_000).contains(&column) {
      return None;
   }
   let path = std::str::from_utf8(image.read(path_addr, len)?).ok()?;
   let rust_source = std::path::Path::new(path).extension().is_some_and(|ext| ext == "rs");
   (rust_source && !path.chars().any(char::is_control)).then_some(at)
}

#[cfg(test)]
#[test]
fn div_new_needs_a_location_in_its_call_gap() {
   const PAGE: usize = 0x1000;
   const TABLE: usize = 0x2000;
   const LOCATION: usize = TABLE + 24;
   const SOURCE_PATH: &[u8] = b"settings/page.rs";
   let mut code = vec![
      0xe8, 0x3b, 0, 0, 0,             // earlier call, without a Location load
      0x48, 0x8d, 0x35, 0x0c, 0x10, 0, 0, // lea rsi,[rip + LOCATION]
      0xe8, 0x30, 0, 0, 0,             // div_new -> 0x1041
      0x48, 0x8d, 0x35, 0xe8, 0x0f, 0, 0, // lea rsi,[rip + TABLE]
      0xe8, 0x25, 0, 0, 0,             // another call, with a different static
      0x48, 0x8d, 0x35, 0xf4, 0x0f, 0, 0, // lea rsi,[rip + LOCATION]
      0xff, 0xd0,                      // call rax, consumes the load
      0xe8, 0x18, 0, 0, 0,             // last call, no Location in its gap
   ];
   let lines = disasm(&code, PAGE, usize::MAX);
   code.resize(0x44, 0xc3);
   let mut data = vec![0u8; 24];
   data.extend_from_slice(&(LOCATION + 24).to_le_bytes());
   data.extend_from_slice(&SOURCE_PATH.len().to_le_bytes());
   data.extend_from_slice(&1u32.to_le_bytes());
   data.extend_from_slice(&1u32.to_le_bytes());
   data.extend_from_slice(SOURCE_PATH);
   let mut image = Image {
      path: String::new(),
      build_id: None,
      segments: vec![
         phoenix_hook::image::Segment { addr: PAGE, bytes: code.into(), executable: true, writable: false },
         phoenix_hook::image::Segment { addr: TABLE, bytes: data.into(), executable: false, writable: false },
      ],
      eh_frame_hdr: None,
      arm_exidx: None,
      pdata: None,
      pointer_width: 8,
   };
   assert_eq!(div_new_before(&image, &lines), Ok((2, 0x1041, LOCATION, 0x1005)));
   image.segments[1].executable = true;
   assert!(div_new_before(&image, &lines).is_err());
}

/// `StyleRefinement` field offsets, read by name from its derived `Debug`.
/// Edges are `[top, right, bottom, left]`, corners `[top_left, top_right,
/// bottom_right, bottom_left]` and sizes `[width, height]`.
#[derive(Debug, Clone, Copy)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct StyleOffsets {
   /// `StyleRefinement` bytes, from `Interactivity::default`'s box.
   pub bytes:           usize,
   pub font_size:       usize,
   pub line_height:     usize,
   pub font_family:     usize,
   pub text_color:      usize,
   pub white_space:     usize,
   pub flex_shrink:     usize,
   pub background:      usize,
   pub border_color:    usize,
   pub overflow_x:      usize,
   pub position:        usize,
   pub flex_wrap:       usize,
   pub display:         usize,
   pub align_items:     usize,
   pub justify_content: usize,
   pub border_widths:   [usize; 4],
   pub corner_radii:    [usize; 4],
   pub padding:         [usize; 4],
   pub inset:           [usize; 4],
   pub gap:             [usize; 2],
   pub size:            [usize; 2],
   pub min_size:        [usize; 2],
}

/// `mana_gpui::components::switch::Switch`.
#[derive(Debug, Clone, Copy)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SwitchLayout {
   pub size:        usize,
   pub label:       usize,
   pub description: usize,
   pub on_change:   usize,
}

fn debug_offsets(image: &Image<'_>, func: usize, depth: usize) -> HashMap<String, usize> {
   let mut out = HashMap::new();
   let Some(code) = image
      .function_bounds(func)
      .and_then(|(start, end)| image.read(start, end - start))
   else {
      return out;
   };
   for field in phoenix_hook::x86::debug_fields(Abi::of(image), code, func) {
      let Some(name) = image
         .read(field.name, field.name_len)
         .and_then(|name| std::str::from_utf8(name).ok())
      else {
         continue;
      };
      if out.contains_key(name) {
         continue;
      }
      out.insert(name.to_owned(), field.offset);
      let fmt = field
         .vtable
         .and_then(|vtable| image.read_usize(vtable + 0x18));
      if depth > 0
         && let Some(fmt) = fmt.filter(|&fmt| image.is_code(fmt))
      {
         for (inner, offset) in debug_offsets(image, fmt, depth - 1) {
            if let Some(offset) = field.offset.checked_add(offset) {
               out.entry(format!("{name}.{inner}")).or_insert(offset);
            }
         }
      }
   }
   out
}

/// `<StyleRefinement as Debug>::fmt`, the one loader of a `StyleRefinement`
/// literal that prints `text`, `padding` and `gap`.
#[expect(clippy::too_many_lines, reason = "one line per decoded field")]
fn style_offsets(image: &Image<'_>, bytes: usize) -> Found<(StyleOffsets, usize)> {
   let leas = string_leas(image, &[b"StyleRefinement"]);
   let mut funcs: Vec<usize> = leas
      .values()
      .flatten()
      .filter_map(|&lea| Some(image.function_bounds(lea)?.0))
      .collect();
   funcs.sort_unstable();
   funcs.dedup();
   let found: Vec<(usize, HashMap<String, usize>)> = funcs
      .into_iter()
      .map(|func| (func, debug_offsets(image, func, 1)))
      .filter(|(_, fields)| {
         ["text", "padding", "gap"]
            .iter()
            .all(|field| fields.contains_key(*field))
      })
      .collect();
   let [(fmt, fields)] = &found[..] else {
      return Err(format!(
         "StyleRefinement Debug matched {} functions",
         found.len()
      ));
   };
   let get = |name: &str| -> Found<usize> {
      fields
         .get(name)
         .copied()
         .ok_or_else(|| format!("StyleRefinement Debug has no {name}"))
   };
   let edges = |name: &str| -> Found<[usize; 4]> {
      Ok([
         get(&format!("{name}.top"))?,
         get(&format!("{name}.right"))?,
         get(&format!("{name}.bottom"))?,
         get(&format!("{name}.left"))?,
      ])
   };
   let axes = |name: &str| -> Found<[usize; 2]> {
      Ok([
         get(&format!("{name}.width"))?,
         get(&format!("{name}.height"))?,
      ])
   };
   let style = StyleOffsets {
      bytes,
      font_size: get("text.font_size")?,
      line_height: get("text.line_height")?,
      font_family: get("text.font_family")?,
      text_color: get("text.color")?,
      white_space: get("text.white_space")?,
      flex_shrink: get("flex_shrink")?,
      background: get("background")?,
      border_color: get("border_color")?,
      overflow_x: get("overflow.x")?,
      position: get("position")?,
      flex_wrap: get("flex_wrap")?,
      display: get("display")?,
      align_items: get("align_items")?,
      justify_content: get("justify_content")?,
      border_widths: edges("border_widths")?,
      corner_radii: [
         get("corner_radii.top_left")?,
         get("corner_radii.top_right")?,
         get("corner_radii.bottom_right")?,
         get("corner_radii.bottom_left")?,
      ],
      padding: edges("padding")?,
      inset: edges("inset")?,
      gap: axes("gap")?,
      size: axes("size")?,
      min_size: axes("min_size")?,
   };
   // The widest value the runtime writes into each field: `Option<Hsla>` is
   // 20 bytes, `Option<Background>` 0x48, a `SharedString` 24, a length 8.
   let single = [
      (style.font_size, 8),
      (style.line_height, 8),
      (style.font_family, 24),
      (style.text_color, 20),
      (style.white_space, 1),
      (style.flex_shrink, 8),
      (style.background, 0x48),
      (style.border_color, 20),
      (style.overflow_x, 1),
      (style.position, 1),
      (style.flex_wrap, 1),
      (style.display, 1),
      (style.align_items, 1),
      (style.justify_content, 1),
   ];
   let lengths = [
      &style.border_widths[..],
      &style.corner_radii,
      &style.padding,
      &style.inset,
      &style.gap,
      &style.size,
      &style.min_size,
   ]
   .into_iter()
   .flatten()
   .map(|&at| (at, 8));
   if let Some(end) = single
      .into_iter()
      .chain(lengths)
      .map(|(at, len)| at.saturating_add(len))
      .max()
      && end > bytes
   {
      return Err(format!(
         "StyleRefinement is {bytes:#x} bytes, its fields reach {end:#x}"
      ));
   }
   Ok((style, *fmt))
}

/// Style and switch fields the native settings page uses.
#[derive(Debug, Clone, Copy)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SettingsLayout {
   pub style:  StyleOffsets,
   pub switch: SwitchLayout,
}

/// Decodes only the style and `Switch` layouts.
///
/// [`gpui_layouts`] also requires the `Button` calls, which a page with no
/// buttons does not need. Keeping this narrower lets the settings tab load on
/// a build where the button anchor moved.
pub fn gpui_settings_layout(image: &Image<'_>, gpui: &Gpui) -> Found<SettingsLayout> {
   let switch = gpui_switch_layout(image, gpui)?;
   Ok(SettingsLayout {
      style: gpui_style(image, gpui)?,
      switch,
   })
}

/// The `Switch` fields only. The style offsets are located separately so a
/// cached style result can be reused without decoding the big Debug function
/// again.
pub fn gpui_switch_layout(image: &Image<'_>, gpui: &Gpui) -> Found<SwitchLayout> {
   let abi = Abi::of(image);
   let code = function_code(image, gpui.switch_on_change, "Switch::on_change")?;
   let (on_change, switch_size) =
      rc_store(code).ok_or("Switch::on_change Rc store not found")?;
   let switch_size = fits(
      "Switch",
      switch_size.ok_or("Switch::on_change return copy not found")?,
      layout::SCRATCH_CAP,
   )?;
   let setter_field = |func: usize, name: &str| -> Found<usize> {
      let code = function_code(image, func, name)?;
      shared_string_setter(code)
         .or_else(|| {
            let &(_, inner) = calls_in(image, func, code.len()).first()?;
            shared_string_setter(function_code(image, inner, name).ok()?)
         })
         .ok_or_else(|| format!("{name} setter not found"))
   };
   let label = setter_field(gpui.switch_label, "Switch::label")?;
   let description = setter_field(gpui.switch_desc, "Switch::description")?;
   if label.max(description) + 24 > switch_size || on_change + 16 > switch_size {
      return Err("Switch fields sit past the Switch".to_owned());
   }
   let end = image
      .function_bounds(gpui.switch_new)
      .map_or(gpui.switch_new + 0x800, |(_, end)| end);
   let new = image
      .read(gpui.switch_new, end - gpui.switch_new)
      .ok_or("Switch::new is unmapped")?;
   if !phoenix_hook::x86::sret_stores(abi, new, gpui.switch_new)
      .iter()
      .any(|&(at, _)| at == on_change)
   {
      return Err("Switch::new no longer sets on_change".to_owned());
   }
   Ok(SwitchLayout {
      size: switch_size,
      label,
      description,
      on_change,
   })
}

/// Finds the `StyleRefinement` offsets used by desktop rendering hooks.
pub fn gpui_style(image: &Image<'_>, gpui: &Gpui) -> Found<StyleOffsets> {
   gpui_style_anchored(image, gpui).map(|(style, _)| style)
}

/// The style offsets plus the `StyleRefinement as Debug` function they were
/// read from, so a cached result can be tied back to the current code.
pub fn gpui_style_anchored(image: &Image<'_>, gpui: &Gpui) -> Found<(StyleOffsets, usize)> {
   let abi = Abi::of(image);
   // The runtime builds every `Div` in a 0x100-byte buffer. If a new build
   // grows the struct, its constructor's return stores would run past that
   // buffer; refuse the locator instead of overflowing it.
   let (div_start, div_end) = image
      .function_bounds(gpui.div_new)
      .ok_or("Div::new has no unwind entry")?;
   let div_code = image
      .read(div_start, div_end - div_start)
      .ok_or("Div::new is unmapped")?;
   if let Some(extent) = phoenix_hook::x86::sret_stores(abi, div_code, div_start)
      .into_iter()
      .map(|(at, size)| at.saturating_add(size))
      .max()
   {
      fits("Div", extent, layout::DIV_CAP)?;
   }
   let box_alloc = |func: usize, limit: usize| alloc_size(abi, image.read(func, limit)?);
   let (_, div_end) = image
      .function_bounds(gpui.div_new)
      .ok_or("Div::new has no unwind entry")?;
   let style_bytes = callees(image, gpui.div_new, div_end)
      .into_iter()
      .filter_map(|callee| box_alloc(callee, 0xC0))
      .find(|&size| (0x200..=0x400).contains(&size))
      .ok_or("Interactivity::default StyleRefinement allocation not found")?;
   style_offsets(image, style_bytes)
}

/// `MessageRow::render`, and where its message keeps the id.
pub struct MessageRow {
   pub func:          usize,
   pub msg_id_offset: usize,
}

/// The one function calling every helper that formats `message-content-{id}`.
pub fn message_row(image: &Image<'_>) -> Found<MessageRow> {
   /// `lea rax, [rcx + disp32]`, the id the template formats.
   const MSG_ID_LEA: Pattern = Pattern::new("48 8D 81 ?? ?? ?? ??");
   let anchor = one(
      "message-content template",
      &image.find_bytes(b"\x10message-content-\xc0\x00"),
   )?;
   let leas = lea_refs(image, anchor);
   if leas.is_empty() {
      return Err("nothing loads the message-content template".to_owned());
   }
   let msg_id_offset = leas
      .iter()
      .find_map(|&lea| {
         let start = lea.saturating_sub(0x60);
         let window = image.read(start, lea - start)?;
         MSG_ID_LEA
            .find_in(window)
            .into_iter()
            .rev()
            .filter_map(|at| imm32(image, start + at + 3))
            .find(|disp| (0x100..=0x2000).contains(disp))
      })
      .ok_or("message id load not found near the template")?;
   let helpers = leas
      .iter()
      .filter_map(|&lea| Some(image.function_bounds(lea)?.0))
      .collect::<HashSet<_>>();
   let common = helpers
      .iter()
      .map(|&helper| callers(image, helper))
      .filter(|parents| !parents.is_empty())
      .reduce(|common, parents| common.intersection(&parents).copied().collect())
      .unwrap_or_default();
   let func = one(
      "MessageRow::render",
      &common.into_iter().collect::<Vec<_>>(),
   )?;
   if !prologues(image).row.at(image, func) {
      return Err("MessageRow::render prologue changed".to_owned());
   }
   Ok(MessageRow {
      func,
      msg_id_offset,
   })
}

/// `build_message_body`, and where its message and row colors sit.
pub struct MessageBody {
   pub func:              usize,
   pub msg_id_offset:     usize,
   pub row_colors_offset: usize,
}

/// The function `MessageRow::render` calls that loads the `message-edited-`
/// template.
pub fn message_body(image: &Image<'_>, render_row: usize) -> Found<MessageBody> {
   // `mov rcx, [arg0 + disp32]`, loading the message id.
   let mut msg_id_mov = rm_disp8(0x8B, Register::RCX, Abi::of(image).arg(0));
   msg_id_mov[2] += 0x40;
   let anchor = one(
      "message-edited template",
      &image.find_bytes(b"\x0fmessage-edited-\xc0\x00"),
   )?;
   let mut found = lea_refs(image, anchor)
      .into_iter()
      .filter_map(|lea| Some(image.function_bounds(lea)?.0))
      .filter(|&func| prologues(image).row.at(image, func))
      .filter(|&func| callers(image, func).contains(&render_row))
      .collect::<Vec<_>>();
   found.sort_unstable();
   found.dedup();
   let func = one("message body builder", &found)?;
   let head = image
      .read(func, 0x120)
      .ok_or("message body builder is unmapped")?;
   let msg_id_offset = head[..0x100]
      .windows(3)
      .enumerate()
      .filter(|(_, w)| *w == msg_id_mov)
      .filter_map(|(at, _)| imm32(image, func + at + 3))
      .find(|disp| (0x100..=0x800).contains(disp))
      .ok_or("message body id load not found")?;
   // Three `mov r32, imm32` with consecutive `RowColors` field offsets
   // `+0xc`, `+0x8` and `+0x4`.
   let row_colors_offset = head
      .windows(15)
      .enumerate()
      .filter(|(_, w)| [w[0], w[5], w[10]].iter().all(|&op| op & 0xF8 == 0xB8))
      .find_map(|(at, _)| {
         let (a, c, d) = (
            imm32(image, func + at + 1)?,
            imm32(image, func + at + 6)?,
            imm32(image, func + at + 11)?,
         );
         (a == c + 4 && c == d + 4 && (0x100..=0x400).contains(&d)).then(|| d - 4)
      })
      .ok_or("message body row colors not found")?;
   Ok(MessageBody {
      func,
      msg_id_offset,
      row_colors_offset,
   })
}

/// Phoenix's Go Live stream quality check:
/// `bool f(&User, has_guild, guild_tier, preset, resolution, fps)`.
///
/// Found from the static 18-entry `ApplicationStreamSettingRequirements` table
/// (starting with Source at 60, 30, and 15 FPS, each requiring full Nitro). The
/// check loads the table in each of its Nitro and guild branches.
pub fn stream_quality(image: &Image<'_>) -> Found<usize> {
   const TABLE_HEAD: [u8; 48] = [
      0x00, 0x00, 0x00, 0x00, 0x3C, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
      0x00, 0x00, 0x00, 0x00, 0x00, 0x1E, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x01, 0x00, 0x00,
      0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x01, 0x00,
      0x00, 0x00, 0x00,
   ];
   let tables = image.find_bytes(&TABLE_HEAD);
   let mut counts: HashMap<usize, usize> = HashMap::new();
   for sites in lea_refs_many(image, &tables).into_values() {
      for site in sites {
         if let Some((func, _)) = image.function_bounds(site) {
            *counts.entry(func).or_default() += 1;
         }
      }
   }
   let candidates: Vec<usize> = counts
      .into_iter()
      .filter(|&(_, count)| count >= 2)
      .map(|(func, _)| func)
      .collect();
   one("stream quality check", &candidates)
}

const GIFT_BUTTON_ID: &[u8] = b"gift-button.wrap";

/// The `jne rel32` that leaves the composer's Nitro gift button out.
///
/// The composer fills an `Option` for the button: its block, after the
/// `gift-button.wrap` id, stores `Some` (`mov qword [rax - 8], 1`) and jumps
/// past the `None` store, `and qword [rsp + disp32], 0`. The first `jne` to
/// just before that store skips the button. Rewriting its two opcode bytes as
/// `nop; jmp` keeps the displacement, and the locator checks both bytes share
/// a word so the rewrite is one atomic store.
pub fn composer_gift(image: &Image<'_>) -> Found<usize> {
   let ids = literal(image, GIFT_BUTTON_ID)
      .into_iter()
      .flat_map(|text| lea_refs(image, text))
      .collect::<Vec<_>>();
   let id = one("gift button id", &ids)?;
   composer_gift_branch(image, id)
}

/// Verify a cached branch using only the code of the enclosing function.
#[must_use]
pub fn composer_gift_site_ok(image: &Image<'_>, site: usize) -> bool {
   image.is_code(site)
      && image.read(site, 2) == Some(&[0x0F, 0x85])
      && image.function_bounds(site).is_some_and(|(start, end)| {
         image.read(start, end - start).is_some_and(|code| {
            rip_leas(code, start).any(|(id, target)| {
               image.read(target, GIFT_BUTTON_ID.len()) == Some(GIFT_BUTTON_ID)
                  && composer_gift_branch(image, id).is_ok_and(|branch| branch == site)
            })
         })
      })
}

fn composer_gift_branch(image: &Image<'_>, id: usize) -> Found<usize> {
   const SOME_THEN_JMP: [u8; 9] = [0x48, 0xC7, 0x40, 0xF8, 0x01, 0x00, 0x00, 0x00, 0xE9];
   const NONE_STORE: [u8; 4] = [0x48, 0x83, 0xA4, 0x24];

   let (start, _) = image
      .function_bounds(id)
      .ok_or("gift button has no function bounds")?;
   let block = image.read(id, 0x200).ok_or("gift button is unmapped")?;
   let some = block
      .windows(SOME_THEN_JMP.len())
      .position(|window| window == SOME_THEN_JMP)
      .ok_or("gift button stores no Some")?;
   let after = rel32_target(image, id + some + SOME_THEN_JMP.len())
      .ok_or("gift button jump does not decode")?;
   let none = after.checked_sub(9).ok_or("gift button jumps to 0")?;
   match image.read(none, 9) {
      Some(store) if store.starts_with(&NONE_STORE) && store[8] == 0 => {},
      _ => {
         return Err(format!(
            "gift button jumps to {after:#x}, after no None store"
         ));
      },
   }
   let code = none
      .checked_sub(start)
      .and_then(|len| image.read(start, len))
      .ok_or("gift button's None store is outside its function")?;
   (0..code.len().saturating_sub(6))
      .find(|&at| {
         code[at..at + 2] == [0x0F, 0x85]
            && rel32_target(image, start + at + 2)
               .is_some_and(|to| (none - 0x20..=none).contains(&to))
      })
      .map(|at| start + at)
      .filter(|&jne| jne % 8 != 7)
      .ok_or_else(|| format!("no jne skips the gift button before {none:#x}"))
}


/// `flag_override` in `StoreState`, from the inlined
/// `(user.flags | flag_override) & 1`:
///
/// ```text
/// cmp dword ptr [base + tag], 1    ; (41) 83 B8..BF <tag> 01
/// jne +0x0e
/// mov r64, qword ptr [base + value] ; 48..4F 8B <modrm> <value>
/// cmp reg2, 1; je +9; jmp +0xe; xor r32, r32; cmp reg2, 1; jne +7
/// or r64, qword ptr [base + flags]  ; 48..4F 0B <modrm> <flags>
/// ```
///
/// The Linux build reads it off `r15`, behind REX prefixes, and lays
/// `StoreState` out differently, so the base register is decoded with them.
/// Reads off `&RwLock<StoreState>` sit 0x10 bytes higher, behind the lock, so
/// the lower pair is the one gateway handlers see.
pub fn staff(image: &Image<'_>) -> Found<StaffField> {
   const CHECK: Pattern = Pattern::new(
      "83 ?? ?? ?? ?? ?? 01 75 0E ?? 8B ?? ?? ?? ?? ?? 83 ?? 01 74 09 EB 0E 31 ?? 83 ?? 01 75 07 \
       ?? 0B ?? ?? ?? ?? ??",
   );
   const LOCK_HEADER: usize = 0x10;
   // `[base + disp32]` with no SIB byte, as `base` with REX.B folded in.
   let base = |rex: u8, modrm: u8| {
      (modrm >> 6 == 0b10 && modrm & 7 != 4).then_some(modrm & 7 | (rex & 1) << 3)
   };
   let rex_w = |byte: u8| (0x48..=0x4F).contains(&byte).then_some(byte);
   let mut found = image
      .scan(CHECK)
      .into_iter()
      .filter_map(|at| {
         let bytes = image.read(at, 37)?;
         let cmp_rex = match at.checked_sub(1).and_then(|before| image.read(before, 1)) {
            Some([0x41]) => 0x41,
            _ => 0x40,
         };
         let cmp = (bytes[1] & 0x38 == 0x38).then(|| base(cmp_rex, bytes[1]))??;
         let mov = base(rex_w(bytes[9])?, bytes[11])?;
         let or = base(rex_w(bytes[30])?, bytes[32])?;
         if cmp != mov || mov != or {
            return None;
         }
         let (tag, value) = (imm32(image, at + 2)?, imm32(image, at + 12)?);
         (value == tag + 8).then_some(StaffField { tag, value })
      })
      .collect::<Vec<_>>();
   found.sort_unstable();
   found.dedup();
   match found[..] {
      [only] => Ok(only),
      [direct, locked]
         if locked.tag == direct.tag + LOCK_HEADER
            && locked.value == direct.value + LOCK_HEADER =>
      {
         Ok(direct)
      },
      _ => {
         Err(format!(
            "staff flag reads disagree ({} variants)",
            found.len()
         ))
      },
   }
}

/// `MessageContextMenu` builder and native `MenuItem` helpers for injecting
/// `phoenix.ui.addMessageAction` entries into right-click and `...` menus.
pub struct MessageContextMenu {
   pub build_fn:          usize,
   pub msg_ptr_offset:    usize,
   pub msg_id_offset:     usize,
   pub channel_id_offset: usize,
   pub props_new:         usize,
   pub with_id:           usize,
   pub with_icon:         usize,
   pub with_color:        usize,
   pub vec_push:          usize,
   pub layout:            MenuLayout,
}

/// `MenuItem` and its `Action` variant.
#[derive(Debug, Clone, Copy)]
pub struct MenuLayout {
   pub size:         usize,
   /// `MenuItemProps` inside `MenuItem::Action`.
   pub props:        usize,
   pub props_size:   usize,
   pub action_tag:   u64,
   /// The click handler `Rc<dyn Fn>`, and the word before it Discord zeroes.
   pub on_click:     usize,
   pub on_click_tag: usize,
}

/// `(reg, base, disp)` of `op r64, [base + disp]` (`REX.W op /r` with a
/// `disp8` or `disp32`) at each offset of `bytes`, register numbers 0 to 15.
fn mem_operands(bytes: &[u8], op: u8) -> impl Iterator<Item = (u8, u8, usize)> + '_ {
   (0..bytes.len()).filter_map(move |at| {
      let [rex, code, modrm, ref rest @ ..] = *bytes.get(at..)? else {
         return None;
      };
      if rex & 0xF8 != 0x48 || code != op || modrm & 7 == 4 {
         return None;
      }
      let disp = match modrm >> 6 {
         1 => usize::from(*rest.first()?),
         2 => u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize,
         _ => return None,
      };
      Some((
         (rex >> 2 & 1) << 3 | modrm >> 3 & 7,
         (rex & 1) << 3 | modrm & 7,
         disp,
      ))
   })
}

/// A register's number, as [`mem_operands`] gives it.
fn number(register: Register) -> u8 {
   let (low, ext) = reg(register);
   ext << 3 | low
}

/// Locates `MessageContextMenu`'s item list builder (`build_fn`), the
/// `message_id` / `channel_id` offsets in its input, and the `MenuItem`
/// builders (`props_new`, `with_id`, `with_icon`, `with_color`, `vec_push`).
#[expect(
   clippy::too_many_lines,
   reason = "cross-checks both Copy Message ID and Delete Message menu blocks"
)]
pub fn message_context_menu(image: &Image<'_>) -> Found<MessageContextMenu> {
   let anchor = one(
      "MessageContextMenu string",
      &literal(image, b"MessageContextMenu"),
   )?;
   let anchor_lea = one("MessageContextMenu xref", &lea_refs(image, anchor))?;
   let (build_fn, build_end) = image
      .function_bounds(anchor_lea)
      .ok_or("MessageContextMenu xref has no unwind entry")?;
   if !prologues(image).row.at(image, build_fn) {
      return Err("MessageContextMenu prologue changed".to_owned());
   }

   // Decode `msg_ptr_offset` (`lea arg0, [arg1 + disp]`) and `msg_id_offset`
   // (`mov reg, [rax + disp]`) from the head.
   let abi = Abi::of(image);
   let (arg0, arg1, rax) = (
      number(abi.arg(0)),
      number(abi.arg(1)),
      number(Register::RAX),
   );
   let head = image
      .read(build_fn, 0x160)
      .ok_or("MessageContextMenu head is unmapped")?;
   let msg_ptr_offset = mem_operands(head, 0x8D)
      .find(|&(reg, base, _)| reg == arg0 && base == arg1)
      .ok_or("MessageContextMenu message ptr offset not found")?
      .2;
   let msg_id_offset = mem_operands(head, 0x8B)
      .find(|&(reg, base, _)| reg != rax && base == rax)
      .ok_or("MessageContextMenu message id offset not found")?
      .2;
   if !(0x20..=0x200).contains(&msg_ptr_offset) || !(0x20..=0x200).contains(&msg_id_offset) {
      return Err(format!(
         "MessageContextMenu offsets out of range (msg={msg_ptr_offset:#x}, id={msg_id_offset:#x})"
      ));
   }

   // Right after `MessageContextMenu`'s anchor call, the 4th call computes
   // message permissions and reads `&message.channel_id` into its second
   // argument, `lea arg1, [msg + disp32]`.
   let post_anchor_calls = calls_in(image, anchor_lea, 0x80);
   let channel_id_offset = post_anchor_calls
      .iter()
      .find_map(|&(_, callee)| {
         let body = image.read(callee, 0x80)?;
         mem_operands(body, 0x8D)
            .find(|&(reg, _, disp)| reg == arg1 && (0x100..=0x300).contains(&disp))
            .map(|(.., disp)| disp)
      })
      .ok_or("MessageContextMenu channel_id offset not found")?;

   // Find the `Copy Message ID` and `Delete Message` `lea`s inside `build_fn`
   // directly (scanning only the ~19 KiB function instead of the whole `.text`).
   let build_bytes = image
      .read(build_fn, build_end - build_fn)
      .ok_or("MessageContextMenu body is unmapped")?;
   let find_in_build = |label: &[u8], name: &str| -> Found<usize> {
      let targets: HashSet<usize> = image.find_bytes(label).into_iter().collect();
      let mut hits = Vec::new();
      for idx in 0..build_bytes.len().saturating_sub(7) {
         if build_bytes[idx] & 0xF0 == 0x40
            && build_bytes[idx + 1] == 0x8D
            && build_bytes[idx + 2] & 0xC7 == 0x05
            && let Some(target) = rel32_target(image, build_fn + idx + 3)
            && targets.contains(&target)
         {
            hits.push(build_fn + idx);
         }
      }
      one(name, &hits)
   };
   let copy_id_lea = find_in_build(b"Copy Message ID", "Copy Message ID in MessageContextMenu")?;
   let delete_lea = find_in_build(b"Delete Message", "Delete Message in MessageContextMenu")?;

   let copy_calls = calls_in(image, copy_id_lea, 0x180);
   if copy_calls.len() < 5 {
      return Err(format!(
         "Copy Message ID block has only {} calls",
         copy_calls.len()
      ));
   }
   let copy_ctor = copy_calls[1].1;
   let with_id = copy_calls[2].1;
   let with_icon = copy_calls[3].1;
   let vec_push = copy_calls[4].1;

   let delete_calls = calls_in(image, delete_lea, 0x150);
   if delete_calls.len() < 6 {
      return Err(format!(
         "Delete Message block has only {} calls",
         delete_calls.len()
      ));
   }
   if delete_calls[2].1 != with_id
      || delete_calls[3].1 != with_icon
      || delete_calls[5].1 != vec_push
   {
      return Err("Copy Message ID and Delete Message helpers disagree".to_owned());
   }
   let with_color = delete_calls[4].1;

   // Walk `copy_ctor -> wrapper -> MenuItem::new_core -> MenuItemProps::new`
   // and verify the `MenuItemProps` size (`0x1C8`) and `Action` tag (`2`).
   let wrapper = straight_calls(image, copy_ctor)
      .last()
      .ok_or("copy-id ctor has no inner call")?
      .1;
   let core_ctor = straight_calls(image, wrapper)
      .last()
      .ok_or("MenuItem ctor wrapper has no core call")?
      .1;
   let core_bytes = function_code(image, core_ctor, "MenuItem core ctor")?;
   let props_new = calls_in(image, core_ctor, core_bytes.len())
      .first()
      .ok_or("MenuItem core ctor has no props_new call")?
      .1;
   let layout = menu_layout(image, core_bytes, vec_push)?;

   Ok(MessageContextMenu {
      build_fn,
      msg_ptr_offset,
      msg_id_offset,
      channel_id_offset,
      props_new,
      with_id,
      with_icon,
      with_color,
      vec_push,
      layout,
   })
}

/// Reads [`MenuLayout`] from the `MenuItem::Action` core constructor and
/// `Vec<MenuItem>::push`.
///
/// The constructor copies `MenuItemProps` in (`lea rdi, [sret + props];
/// lea rsi, ..; mov ecx, size; rep movsb`), clears the handler's tag (`and
/// qword [sret + d8], 0`), stores the `Rc<dyn Fn>` handler, and writes the
/// variant (`mov qword [sret], tag`). The push strides by the item size
/// (`imul reg, reg, size`).
fn menu_layout(image: &Image<'_>, core: &[u8], vec_push: usize) -> Found<MenuLayout> {
   let copy = core
      .windows(7)
      .position(|w| w[0] == 0xB9 && w[5..] == [0xF3, 0xA4])
      .ok_or("MenuItemProps copy not found")?;
   let props_size = imm_after(&core[copy..], &[0xB9]).ok_or("MenuItemProps size not found")?;
   let props = core[copy.saturating_sub(12)..copy]
      .windows(4)
      .find(|w| w[..2] == [0x48, 0x8D] && w[2] & 0xF8 == 0x78 && w[2] != 0x7C)
      .map(|w| usize::from(w[3]))
      .ok_or("MenuItemProps offset not found")?;
   let tail = &core[copy..];
   let (on_click, _) = rc_store(tail).ok_or("MenuItem handler store not found")?;
   let on_click_tag = tail
      .windows(5)
      .find(|w| w[..2] == [0x48, 0x83] && w[2] & 0xF8 == 0x60 && w[2] != 0x64 && w[4] == 0)
      .map(|w| usize::from(w[3]))
      .ok_or("MenuItem handler tag not found")?;
   let action_tag = tail
      .windows(7)
      .find(|w| w[..2] == [0x48, 0xC7] && w[2] < 8 && w[2] != 4 && w[2] != 5)
      .map(|w| u64::from(u32::from_le_bytes([w[3], w[4], w[5], w[6]])))
      .filter(|&tag| tag < 0x10)
      .ok_or("MenuItem::Action tag not found")?;
   let push = function_code(image, vec_push, "Vec<MenuItem>::push")?;
   let size = push
      .windows(7)
      .find(|w| w[0] & 0xF0 == 0x40 && w[1] == 0x69 && w[2] >= 0xC0)
      .map(|w| u32::from_le_bytes([w[3], w[4], w[5], w[6]]) as usize)
      .ok_or("Vec<MenuItem>::push stride not found")?;
   let size = fits("MenuItem", size, layout::SCRATCH_CAP)?;
   if props + props_size > size || on_click + 16 > size || on_click_tag + 8 > size {
      return Err("MenuItem fields sit past the MenuItem".to_owned());
   }
   Ok(MenuLayout {
      size,
      props,
      props_size,
      action_tag,
      on_click,
      on_click_tag,
   })
}

/// A `<T as IntoElement>::into_any_element` wrapper, the one small loader of
/// the type name `T` that copies `T` once (`mov arg2, size; call memcpy`), and
/// that size.
fn find_into_any(
   image: &Image<'_>,
   leas: &HashMap<usize, Vec<usize>>,
   type_name: &[u8],
) -> Found<(usize, usize)> {
   let len = mov_imm32(Abi::of(image).arg(2));
   let mut found = Vec::new();
   for addr in image.find_bytes(type_name) {
      for &lea in leas.get(&addr).into_iter().flatten() {
         let Some((start, end)) = image.function_bounds(lea) else {
            continue;
         };
         if end.saturating_sub(start) >= 0x100 || found.iter().any(|&(f, _)| f == start) {
            continue;
         }
         let Some(code) = image.read(start, end - start) else {
            continue;
         };
         // Whole instructions only: a `mov edx, imm32` is one `BA` byte, which
         // a displacement can hold too.
         let copies: Vec<usize> = phoenix_hook::x86::disasm(code, start, usize::MAX)
            .into_iter()
            .filter(|line| line.len == len.len() + 4)
            .filter_map(|line| imm_after(code.get(line.addr - start..)?.get(..line.len)?, &len))
            .collect();
         if let [size] = copies[..] {
            found.push((start, size));
         }
      }
   }
   let label = std::str::from_utf8(type_name).unwrap_or("into_any");
   let (func, size) = one(label, &found)?;
   Ok((func, fits(label, size, layout::SCRATCH_CAP)?))
}

/// The loads of every copy of each of `needles`, from one pass over `.text`.
fn string_leas(image: &Image<'_>, needles: &[&[u8]]) -> HashMap<usize, Vec<usize>> {
   let targets: Vec<usize> = needles
      .iter()
      .flat_map(|needle| image.find_bytes(needle))
      .collect();
   lea_refs_many(image, &targets)
}

/// What the native modal overlay builds and hooks.
///
/// GPUI's Wayland frame scheduling, which [`wayland_frame`] locates.
///
/// Each `WaylandWindow` is `{state, callbacks, status, ping, requested}`:
/// `status` an `Rc<Cell<u8>>` (7 idle, 5 requested, 1 in flight, 2 again),
/// `ping` the calloop `Ping` whose callback calls [`Self::frame`] on every
/// requested window, and `requested` an `Rc<Cell<Option<Instant>>>`.
#[derive(Debug, Clone, Copy)]
pub struct WaylandFrame {
   /// `WaylandWindowStatePtr::frame(&window, requested, force)`, which hands
   /// the window's `request_frame` callback `state + force_render` as its
   /// `force_render`.
   pub frame:        usize,
   pub force_render: usize,
   /// calloop's `Ping::ping(&ping)`, safe from any thread.
   pub ping:         usize,
}

/// Locates [`WaylandFrame`] from `frame`'s start and the `request_frame` that
/// moves `status` from idle to requested and pings, on System V builds.
pub fn wayland_frame(image: &Image<'_>) -> Found<WaylandFrame> {
   const FRAME: Pattern = Pattern::new(
      "55 41 57 41 56 41 55 41 54 53 48 81 EC ?? ?? ?? ?? 48 8B 6F 10 C6 45 10 01 4C 8B 2F 49 83 \
       7D 10 00 0F 85 ?? ?? ?? ?? 41 C6 85 ?? ?? ?? ?? 00 41 80 BD ?? ?? ?? ?? 02 0F 93 C0 4C 8B \
       67 08 49 83 7C 24 10 00 0F 85 ?? ?? ?? ?? 45 0F B6 85",
   );
   const FRAME_LEN: usize = 78;
   /// `status` at +0x10, idle 7 to requested 5, `requested` at +0x20 set to
   /// `Instant::now()`, then a tail call to `Ping::ping(&self.ping)` at +0x18.
   const REQUEST: Pattern = Pattern::new(
      "48 8B 47 10 0F B6 48 10 83 F9 07 74 ?? 83 F9 01 75 ?? C6 40 10 02 48 83 C4 08 5B 41 5E C3 \
       C6 40 10 05 4C 8B 77 20 48 89 FB FF 15 ?? ?? ?? ?? 49 89 46 10 41 89 56 18 48 83 C3 18 48 \
       89 DF 48 83 C4 08 5B 41 5E FF 25",
   );
   const REQUEST_LEN: usize = 71;
   let frame = one("Wayland frame", &image.scan(FRAME))?;
   let force_render =
      imm32(image, frame + FRAME_LEN).ok_or("Wayland frame force_render did not decode")?;
   let request = one("Wayland request_frame", &image.scan(REQUEST))?;
   let ping = rel32_target(image, request + REQUEST_LEN)
      .and_then(|slot| image.read_usize(slot))
      .filter(|&ping| image.is_code(ping))
      .ok_or("Wayland request_frame ping did not decode")?;
   Ok(WaylandFrame {
      frame,
      force_render,
      ping,
   })
}

/// The best of `ranked` (`(count, value)`, sorted down) if it beats the
/// runner-up `margin` times over.
fn clear_winner(what: &str, ranked: &[(usize, usize)], margin: usize) -> Found<usize> {
   match ranked {
      [(top, value), rest @ ..] if rest.first().is_none_or(|&(next, _)| *top >= margin * next) => {
         Ok(*value)
      },
      _ => {
         Err(format!(
            "{what} is ambiguous ({:x?})",
            &ranked[..ranked.len().min(4)]
         ))
      },
   }
}

/// Native Mana/GPUI `FieldState`, `TextInput`, and `TextArea` bindings for
/// in-app URL entry.
pub struct TextFields {
   pub cx_new_single:       usize,
   pub cx_new_multiline:    usize,
   pub entity_map_get:      usize,
   pub entity_downgrade:    usize,
   pub weak_drop:           usize,
   pub text_get:            usize,
   pub set_value:           usize,
   pub update_entity_dyn:   usize,
   pub arc_drop_slow:       usize,
   pub text_input_new:      usize,
   pub text_input_into_any: usize,
   pub text_area_new:       usize,
   pub text_area_into_any:  usize,
   pub layout:              FieldLayout,
}

/// Mana `FieldState`, the hosted `TextInput` and `TextArea` built on it, and
/// the GPUI handles they go through.
#[derive(Debug, Clone, Copy)]
pub struct FieldLayout {
   pub text_input_size:   usize,
   pub text_input_entity: usize,
   pub text_area_size:    usize,
   pub text_area_entity:  usize,
   /// `TextArea`'s `min_rows: Option<u8>`, with `max_rows` 2 bytes on, or
   /// `None` when `TextArea::new` no longer shows them.
   pub text_area_rows:    Option<usize>,
   /// `FieldState`'s `Option<SharedString>` slots: the two placeholders and
   /// the value `set_value` clears.
   pub placeholders:      [usize; 2],
   pub pending_value:     usize,
   /// `App`'s `EntityMap`.
   pub app_entities:      usize,
   /// The `Weak` inside a `WeakEntity`, what `weak_drop` takes a pointer to.
   pub weak_ptr:          usize,
}

/// `FieldState::new(out, a, b)` and `new_multiline`, thunks that pass their
/// arguments on to `inner(out, multiline, a, b)`, and that inner function:
/// the pair whose inner function ends by clearing three
/// `Option<SharedString>`s. Win64 calls it; System V calls or tail-jumps to
/// it.
fn field_state_new(image: &Image<'_>, abi: Abi) -> Found<(usize, usize, usize)> {
   /// Thunk patterns and where the call or jump to the inner function sits.
   type Thunks<'a> = &'a [(Pattern, usize)];
   let (singles, multis): (Thunks<'_>, Thunks<'_>) = match abi {
      Abi::Win64 => {
         (
            &[(
               Pattern::new("56 48 83 EC 20 4D 89 C1 49 89 D0 48 89 CE 31 D2 E8"),
               16,
            )],
            &[(
               Pattern::new("56 48 83 EC 20 4D 89 C1 49 89 D0 48 89 CE B2 01 E8"),
               16,
            )],
         )
      },
      Abi::SysV => {
         (
            &[
               (Pattern::new("48 89 D1 48 89 F2 31 F6"), 8),
               (Pattern::new("53 48 89 D1 48 89 F2 48 89 FB 31 F6"), 12),
            ],
            &[
               (Pattern::new("48 89 D1 48 89 F2 6A 01 5E"), 9),
               (
                  Pattern::new("53 48 89 D1 48 89 F2 48 89 FB BE 01 00 00 00"),
                  15,
               ),
            ],
         )
      },
   };
   let inner = |at: usize| {
      let code = image.read(at, 6)?;
      call_target(image, code, at)
         .map(|(_, target)| target)
         .or_else(|| jump_target(image, code, at))
   };
   let thunks = |shapes: &[(Pattern, usize)]| -> Vec<(usize, usize)> {
      shapes
         .iter()
         .flat_map(|&(pattern, at)| {
            image
               .scan(pattern)
               .into_iter()
               .filter_map(move |thunk| Some((thunk, inner(thunk + at)?)))
         })
         .collect()
   };
   let multis: HashMap<usize, usize> = thunks(multis)
      .into_iter()
      .map(|(thunk, target)| (target, thunk))
      .collect();
   let pairs: Vec<(usize, usize, usize)> = thunks(singles)
      .into_iter()
      .filter(|&(_, target)| field_slots(image, target).is_some())
      .filter_map(|(thunk, target)| Some((thunk, *multis.get(&target)?, target)))
      .collect();
   one("FieldState::new thunks", &pairs)
}

/// The last three `None` stores `FieldState::new` ends with, in its own body
/// or, where System V outlines its tail, in the one callee that holds them.
fn field_slots(image: &Image<'_>, inner: usize) -> Option<Vec<usize>> {
   let last3 = |func: usize| {
      let slots = none_stores(function_code(image, func, "").ok()?);
      slots
         .get(slots.len().checked_sub(3)?..)
         .map(<[usize]>::to_vec)
   };
   last3(inner).or_else(|| {
      let (start, end) = image.function_bounds(inner)?;
      calls_in(image, start, end - start)
         .into_iter()
         .find_map(|(_, callee)| last3(callee))
   })
}

/// `(site, callee)` of the direct and `[rip + slot]` calls among the first
/// `max` instructions from `start` to `end`.
fn decoded_calls(image: &Image<'_>, start: usize, end: usize, max: usize) -> Vec<(usize, usize)> {
   let Some(body) = image.read(start, end.saturating_sub(start)) else {
      return Vec::new();
   };
   phoenix_hook::x86::disasm(body, start, max)
      .into_iter()
      .filter(|line| line.text.starts_with("call "))
      .filter_map(|line| {
         let code = image.read(line.addr, line.len)?;
         Some((line.addr, call_target(image, code, line.addr)?.1))
      })
      .collect()
}

/// The end of the first `ret` between `start` and `end`. ELF builds place
/// their landing pads after it.
fn first_ret(image: &Image<'_>, start: usize, end: usize) -> usize {
   image.read(start, end - start).map_or(end, |body| {
      phoenix_hook::x86::disasm(body, start, usize::MAX)
         .into_iter()
         .find(|line| line.text == "ret")
         .map_or(end, |line| line.addr + line.len)
   })
}

/// `inc qword ptr [base + disp32]`, the `App` pending-update bump.
fn inc_disp32(base: Register) -> [u8; 3] {
   let (number, ext) = reg(base);
   [0x48 | ext, 0xFF, 0x80 | number]
}

/// Locates Mana `FieldState` creation, text read/write, and hosted
/// `TextInput`/`TextArea` element constructors.
#[expect(
   clippy::too_many_lines,
   reason = "resolves and cross-checks FieldState, TextInput, and TextArea together"
)]
pub fn text_fields(image: &Image<'_>) -> Found<TextFields> {
   const READ_PANIC: &[u8] = b"readmana_gpui::components::rich_text::state::RichTextState";
   const TEXT_INPUT_TYPE: &[u8] = b"mana_html::hosted::text_input::TextInput";
   const TEXT_AREA_TYPE: &[u8] = b"mana_html::hosted::text_area::TextArea";

   let abi = Abi::of(image);
   let (ctor_single, ctor_multi, inner_a) = field_state_new(image, abi)?;

   // Single pass over direct calls to find callers of both `FieldState` thunks.
   let mut single_callers = HashSet::new();
   let mut multi_callers = HashSet::new();
   for (site, callee) in call_sites(image, |t| t == ctor_single || t == ctor_multi) {
      if let Some((func, _)) = image.function_bounds(site) {
         if callee == ctor_single {
            single_callers.insert(func);
         } else {
            multi_callers.insert(func);
         }
      }
   }

   let pick_cx_new = |candidates: &HashSet<usize>,
                      ctor: usize,
                      name: &str|
    -> Found<(usize, usize, usize, usize)> {
      let mut matches: Vec<(usize, usize, usize, usize)> = candidates
         .iter()
         .filter_map(|&func| {
            let (start, end) = image.function_bounds(func)?;
            let end = first_ret(image, start, end);
            let head = image.read(start, 0x30)?;
            // `cx.new(app, window)` bumps `app`'s pending updates and keeps
            // `window` for the constructor.
            let (window, window_ext) = reg(abi.arg(2));
            let keeps_window = head.windows(3).any(|w| {
               w[0] & 0xFC == 0x48 | window_ext << 2
                  && w[1] == 0x89
                  && w[2] & 0xF8 == 0xC0 | window << 3
            });
            if !head.windows(3).any(|w| w == inc_disp32(abi.arg(1))) || !keeps_window {
               return None;
            }
            let calls: Vec<usize> = decoded_calls(image, start, end, 300)
               .into_iter()
               .map(|(_, callee)| callee)
               .collect();
            if end - start > 0x260 || calls.len() != 10 || calls[4] != ctor {
               return None;
            }
            Some((start, calls[1], calls[3], calls[5]))
         })
         .collect();
      matches.sort_by_key(|(addr, ..)| *addr);
      matches
         .into_iter()
         .next()
         .ok_or_else(|| format!("{name} not found"))
   };

   let (cx_new_single, entity_clone, entity_downgrade, weak_drop) =
      pick_cx_new(&single_callers, ctor_single, "cx.new(FieldState::new)")?;
   let (cx_new_multiline, m_clone, m_down, m_weak) = pick_cx_new(
      &multi_callers,
      ctor_multi,
      "cx.new(FieldState::new_multiline)",
   )?;
   if entity_clone != m_clone || entity_downgrade != m_down || weak_drop != m_weak {
      return Err("cx.new single/multiline helpers disagree".to_owned());
   }

   // Set C: every function referencing any copy of the `RichTextState` "read"
   // panic string (may appear in multiple CGUs).
   // COFF merges the panic's verb into the type name's literal, ELF loads the
   // bare name.
   let read_panic = match abi {
      Abi::Win64 => READ_PANIC,
      Abi::SysV => &READ_PANIC[b"read".len()..],
   };
   let leas = string_leas(image, &[read_panic, TEXT_INPUT_TYPE, TEXT_AREA_TYPE]);
   let read_panics = image.find_bytes(read_panic);
   if read_panics.is_empty() {
      return Err("read RichTextState panic not found".to_owned());
   }
   let mut set_c: Vec<(usize, usize)> = read_panics
      .into_iter()
      .flat_map(|addr| leas.get(&addr).into_iter().flatten().copied())
      .filter_map(|lea| image.function_bounds(lea))
      .collect();
   set_c.sort_unstable();
   set_c.dedup();

   let c_calls: Vec<(usize, Vec<(usize, usize)>)> = set_c
      .iter()
      .map(|&(start, end)| (start, decoded_calls(image, start, end, 600)))
      .collect();
   let c_set: HashSet<usize> = set_c.iter().map(|&(start, _)| start).collect();

   // `text_get(out, field, app)` opens with `lea arg0, [app + entities]` for
   // `EntityMap::get`, which tells it from `Entity::read(entity, app)` that
   // ELF builds keep out of line.
   let entities_lea = rm_disp8(0x8D, abi.arg(0), abi.arg(2));
   let app_entities_of = |func: usize| {
      image.read(func, 0x40).and_then(|head| {
         head
            .windows(4)
            .find(|w| w[..3] == entities_lea)
            .map(|w| usize::from(w[3]))
      })
   };
   // `text_get` is the member of C called by the most other members of C (>= 3).
   let mut caller_counts: HashMap<usize, usize> = HashMap::new();
   for (func, calls) in &c_calls {
      let mut seen = HashSet::new();
      for &(_, callee) in calls {
         if callee != *func
            && c_set.contains(&callee)
            && seen.insert(callee)
            && app_entities_of(callee).is_some()
         {
            *caller_counts.entry(callee).or_default() += 1;
         }
      }
   }
   let mut ranked: Vec<(usize, usize)> = caller_counts
      .into_iter()
      .filter(|&(_, count)| count >= 3)
      .map(|(func, count)| (count, func))
      .collect();
   ranked.sort_unstable_by(|a, b| b.cmp(a));
   let text_get = clear_winner("FieldState text_get", &ranked, 2)?;

   let text_get_calls = &c_calls
      .iter()
      .find(|(f, _)| *f == text_get)
      .ok_or("text_get missing from set C")?
      .1;
   let entity_map_get = text_get_calls
      .first()
      .ok_or("text_get has no EntityMap::get call")?
      .1;

   // `set_value` is the member of C whose calls start `[SharedString::from,
   // text_get, ...]`, clears `pending_value` (`mov byte [reg + d8], 0xff`) and
   // updates the `RichTextState` entity by type name (its length in arg 3).
   let rts_len =
      u8::try_from(READ_PANIC.len() - b"read".len()).map_err(|_| "RichTextState name too long")?;
   let len_loads = imm_loads(abi.arg(3), rts_len);
   let loads_len = |code: &[u8]| {
      len_loads
         .iter()
         .any(|load| code.windows(load.len()).any(|w| w == load.as_slice()))
   };
   let set_value_hits: Vec<(usize, &Vec<(usize, usize)>)> = c_calls
      .iter()
      .filter(|(func, calls)| {
         // `SharedString::from(&str)`, which `text_get` ends with too. ELF
         // keeps `set_value::<String>` beside it, which converts first.
         if calls.len() < 4
            || calls[0].1 == entity_map_get
            || calls[1].1 != text_get
            || !text_get_calls
               .iter()
               .any(|&(_, callee)| callee == calls[0].1)
         {
            return false;
         }
         let Some((start, end)) = image.function_bounds(*func) else {
            return false;
         };
         let Some(body) = image.read(start, end - start) else {
            return false;
         };
         // ELF repeats the store on the unwind path.
         let mut stores = none_stores(body);
         stores.dedup();
         stores.len() == 1 && loads_len(body)
      })
      .map(|(f, calls)| (*f, calls))
      .collect();
   if set_value_hits.len() != 1 {
      return Err(format!(
         "FieldState::set_value matched {} functions",
         set_value_hits.len()
      ));
   }
   let (set_value, sv_calls) = set_value_hits[0];

   // `arc_drop_slow` is called right after `lock dec qword ptr [rax]` (`F0 48 FF
   // 08`).
   let arc_drop_slow = sv_calls
      .iter()
      .find_map(|&(site, callee)| {
         let before = image.read(site.saturating_sub(24), 24)?;
         before
            .windows(4)
            .any(|w| w == [0xF0, 0x48, 0xFF, 0x08])
            .then_some(callee)
      })
      .ok_or("Arc<str>::drop_slow not found in FieldState::set_value")?;

   // `update_entity_dyn` is called in `set_value` right after the name's
   // length and begins with `inc qword ptr [arg0 + disp32]`.
   let update_entity_dyn = sv_calls
      .iter()
      .find_map(|&(site, callee)| {
         if !loads_len(image.read(site.saturating_sub(32), 32)?) {
            return None;
         }
         let head = image.read(callee, 0x40)?;
         head
            .windows(3)
            .any(|w| w == inc_disp32(abi.arg(0)))
            .then_some(callee)
      })
      .ok_or("App::update_entity_dyn not found in FieldState::set_value")?;

   // Several hosted elements share `HOSTED_NEW`, so each is the one that fills
   // its own size.
   // Hosted `TextInput::new` and `TextArea::new` clone the entity into the
   // struct first: `add arg0, entity; call entity_clone`, or into a temporary
   // that the lower of two `movups [out + entity], xmm` then moves in.
   let add_arg0 = {
      let (number, ext) = reg(abi.arg(0));
      [0x48 | ext, 0x81, 0xC0 | number]
   };
   let hosted: Vec<(usize, usize, usize)> = call_sites(image, |callee| callee == entity_clone)
      .into_iter()
      .filter_map(|(site, _)| {
         let (at, end) = image
            .function_bounds(site)
            .filter(|&(at, _)| site - at <= 0x10)?;
         let added = image
            .read(site.checked_sub(7)?, 7)
            .filter(|add| add[..3] == add_arg0)
            .and_then(|_| imm32(image, site - 4));
         let entity = added.or_else(|| {
            image
               .read(site, 0x30)?
               .windows(7)
               .take(0x20)
               .filter(|w| w[..2] == [0x0F, 0x11] && w[2] & 0xC0 == 0x80 && w[2] & 7 != 4)
               .map(|w| u32::from_le_bytes([w[3], w[4], w[5], w[6]]) as usize)
               .min()
         })?;
         let extent = phoenix_hook::x86::sret_stores(abi, image.read(at, end - at)?, at)
            .into_iter()
            .map(|(field, len)| field + len)
            .max()?;
         Some((at, entity, extent))
      })
      .collect();
   let hosted_new = |size: usize, name: &str| -> Found<(usize, usize)> {
      let hits: Vec<(usize, usize)> = hosted
         .iter()
         .filter(|&&(_, entity, extent)| {
            extent <= size && size - extent < 8 && entity + 0x20 <= size
         })
         .map(|&(at, entity, _)| (at, entity))
         .collect();
      one(name, &hits)
   };
   let (text_input_into_any, text_input_size) = find_into_any(image, &leas, TEXT_INPUT_TYPE)?;
   let (text_area_into_any, text_area_size) = find_into_any(image, &leas, TEXT_AREA_TYPE)?;
   let (text_input_new, text_input_entity) = hosted_new(text_input_size, "hosted TextInput::new")?;
   let (text_area_new, text_area_entity) = hosted_new(text_area_size, "hosted TextArea::new")?;
   let text_area_rows = function_code(image, text_area_new, "hosted TextArea::new")
      .ok()
      .and_then(|code| text_area_rows(code, text_area_size));

   // `FieldState::new` ends by writing `None` into its three
   // `Option<SharedString>`s; the one `set_value` clears is the pending value.
   let pending_value = none_stores(function_code(image, set_value, "FieldState::set_value")?)[0];
   let slots = field_slots(image, inner_a)
      .filter(|slots| slots.contains(&pending_value))
      .ok_or("FieldState::new no longer clears three SharedString slots")?;
   let placeholders: Vec<usize> = slots
      .iter()
      .copied()
      .filter(|&slot| slot != pending_value)
      .collect();
   let [first, second] = placeholders[..] else {
      return Err("FieldState placeholder slots did not decode".to_owned());
   };

   let app_entities =
      app_entities_of(text_get).ok_or("App entity map offset not found in text_get")?;
   // `entity_downgrade` bumps the weak count: `mov rax, [arg1 + weak]; cmp
   // rax, -1`.
   let weak_load = rm_disp8(0x8B, Register::RAX, abi.arg(1));
   let weak_ptr = image
      .read(entity_downgrade, 0x20)
      .and_then(|head| {
         head
            .windows(8)
            .find(|w| w[..3] == weak_load && w[4..] == [0x48, 0x83, 0xF8, 0xFF])
      })
      .map(|w| usize::from(w[3]))
      .filter(|&weak| weak + 8 <= layout::ENTITY)
      .ok_or("WeakEntity Weak offset not found in entity_downgrade")?;

   Ok(TextFields {
      cx_new_single,
      cx_new_multiline,
      entity_map_get,
      entity_downgrade,
      weak_drop,
      text_get,
      set_value,
      update_entity_dyn,
      arc_drop_slow,
      text_input_new,
      text_input_into_any,
      text_area_new,
      text_area_into_any,
      layout: FieldLayout {
         text_input_size,
         text_input_entity,
         text_area_size,
         text_area_entity,
         text_area_rows,
         placeholders: [first, second],
         pending_value,
         app_entities,
         weak_ptr,
      },
   })
}

/// `TextArea::new` sets `min_rows` and `max_rows`, two `Option<u8>`s side by
/// side, to `None`: the one pair of `mov byte [reg + disp32], 0` stores 2 bytes
/// apart. Discord's callers then store `Some(3)` to `Some(20)` words there.
fn text_area_rows(code: &[u8], size: usize) -> Option<usize> {
   let zeroed: HashSet<usize> = code
      .windows(7)
      .filter(|w| w[0] == 0xC6 && w[1] & 0xF8 == 0x80 && w[1] != 0x84 && w[6] == 0)
      .map(|w| u32::from_le_bytes([w[2], w[3], w[4], w[5]]) as usize)
      .collect();
   let pairs: Vec<usize> = zeroed
      .iter()
      .copied()
      .filter(|&rows| zeroed.contains(&(rows + 2)) && rows + 4 <= size)
      .collect();
   match pairs[..] {
      [rows] => Some(rows),
      _ => None,
   }
}

/// The Settings layer's render, `fn(sret: *mut AnyElement, layer, window, cx)`.
///
/// The one function that loads both its `layer-trap-` focus-trap id and
/// `settings-layer`. It draws above `Workspace::render_overlays`, so plugin
/// modals opened over Settings go inside it.
pub fn settings_layer(image: &Image<'_>) -> Found<usize> {
   /// How far before a match a merged string literal can start.
   const LITERAL_REACH: usize = 512;
   let trap = one("layer-trap- literal", &image.find_bytes(b"layer-trap-"))?;
   // Rust merges literals, so code loads the closest literal start before it.
   let loads = lea_index(image).range(trap.saturating_sub(LITERAL_REACH)..=trap);
   let start = loads.iter().map(|&(_, target)| target).max();
   let mut funcs: Vec<usize> = loads
      .into_iter()
      .filter(|&(_, target)| Some(target) == start)
      .filter_map(|(site, _)| Some(image.function_bounds(site)?.0))
      .filter(|&func| {
         image
            .function_bounds(func)
            .and_then(|(start, end)| image.read(start, end - start))
            .is_some_and(|code| {
               rip_leas(code, func)
                  .any(|(_, target)| image.read(target, 14) == Some(b"settings-layer".as_slice()))
            })
      })
      .collect();
   funcs.sort_unstable();
   funcs.dedup();
   let func = one("settings layer render", &funcs)?;
   if !prologues(image).frame.at(image, func) {
      return Err("settings layer render prologue changed".to_owned());
   }
   Ok(func)
}

/// Locates `libdiscord_media::fetch` via its `tracing::Metadata` callsite.
///
/// The callsite static names `"media_fetch"` / `"libdiscord_media::fetch"`,
/// and the desktop runtime hooks the function to unwrap custom badge icon
/// URLs (`/badge-icons/phx_u_<hex>`).
pub fn media_fetch(image: &Image<'_>) -> Found<usize> {
   let name = one(
      "media_fetch tracing name",
      &image.find_bytes(b"media_fetchlibdiscord_media::fetch"),
   )?;
   let target = name + 11;
   let name_bytes = name.to_le_bytes();

   let mut callsites = Vec::new();
   for seg in image.segments.iter().filter(|s| !s.executable) {
      let mut pos = 0;
      while pos + 8 <= seg.bytes.len() {
         let Some(rel) = seg.bytes[pos..]
            .as_chunks::<8>()
            .0
            .iter()
            .position(|chunk| *chunk == name_bytes)
         else {
            break;
         };
         let off = pos + rel * 8;
         let slot = seg.addr + off;
         if image.read_usize(slot + 8) == Some(11)
            && image.read_usize(slot + 0x10) == Some(target)
            && image.read_usize(slot + 0x18) == Some(23)
            && let Some(callsite) = image.read_usize(slot + 0x30)
         {
            callsites.push(callsite);
         }
         pos = off + 8;
      }
   }
   let callsite = one("media_fetch callsite", &callsites)?;

   let mut funcs: Vec<usize> = lea_refs(image, callsite)
      .into_iter()
      .filter_map(|site| Some(image.function_bounds(site)?.0))
      .collect();
   funcs.sort_unstable();
   funcs.dedup();
   let func = one("libdiscord_media::fetch", &funcs)?;
   if !prologues(image).media_fetch.at(image, func) {
      return Err("libdiscord_media::fetch prologue changed".to_owned());
   }
   Ok(func)
}

/// `serde_json::to_value::<Message>`, which Phoenix runs to store a message,
/// and `drop_in_place::<serde_json::Value>`, which frees what it returns.
#[derive(Clone, Copy, Debug)]
pub struct MessageJson {
   /// `fn(out: *mut Result<Value, Error>, message: *const Message)`.
   pub to_value:   usize,
   /// `fn(value: *mut Value)`.
   pub drop_value: usize,
}

/// Locates [`MessageJson`].
///
/// `to_value` is the one function that loads `"mention_everyone"` whose first
/// string is the struct name `Message` and whose next are the fields `id`,
/// `channel_id` and `guild_id`, with a `type` key and no `kind` (another
/// `Message` model's). The drop glue reads `Value`'s tag from the niche in its
/// first word (`5` for an object), and drops an object's index table of
/// 8-byte slots aligned to 16; every copy of it is the same function.
pub fn message_json(image: &Image<'_>) -> Found<MessageJson> {
   const DECODE: Pattern = Pattern::new(
      "48 8B ?? 48 B9 00 00 00 00 00 00 00 80 48 31 C1 48 85 C0 B8 05 00 00 00 48 0F 48 C1 48 83 \
       F8 03",
   );
   let leas = lea_index(image);
   let mut funcs: Vec<(usize, usize)> = image
      .find_bytes(b"mention_everyone")
      .into_iter()
      .flat_map(|name| leas.sites(name))
      .filter_map(|site| image.function_bounds(site))
      .collect();
   funcs.sort_unstable();
   funcs.dedup();
   let starts = |s: &[u8], prefix: &[u8]| s.starts_with(prefix);
   let found: Vec<usize> = funcs
      .into_iter()
      .filter(|&(start, end)| {
         let Some(code) = image.read(start, end - start) else {
            return false;
         };
         let strings: Vec<&[u8]> = rip_leas(code, start)
            .filter_map(|(_, target)| image.read(target, 16))
            .collect();
         let [first, id, channel, guild, ..] = strings.as_slice() else {
            return false;
         };
         starts(first, b"Message")
            && starts(id, b"id")
            && starts(channel, b"channel_id")
            && starts(guild, b"guild_id")
            && strings.iter().any(|s| starts(s, b"type"))
            && !strings.iter().any(|s| starts(s, b"kind"))
      })
      .map(|(start, _)| start)
      .collect();
   let to_value = one("Message to_value", &found)?;

   let table_drop: &[u8] = match Abi::of(image) {
      Abi::Win64 => &[0x41, 0xB8, 8, 0, 0, 0, 0x41, 0xB9, 0x10, 0, 0, 0],
      Abi::SysV => &[0xBA, 8, 0, 0, 0, 0xB9, 0x10, 0, 0, 0],
   };
   let drop_value = image
      .scan(DECODE)
      .into_iter()
      .find_map(|hit| {
         let start = image.function_containing(hit)?;
         let tail = image.read(hit, 0xA0)?;
         (hit - start < 0x30 && tail.windows(table_drop.len()).any(|w| w == table_drop))
            .then_some(start)
      })
      .ok_or("serde_json::Value drop glue not found")?;
   Ok(MessageJson {
      to_value,
      drop_value,
   })
}

/// Each `lea r64, [rip + disp32]` in `code` mapped at `addr`, as (instruction,
/// target).
fn rip_leas(code: &[u8], addr: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
   memchr::memchr_iter(0x8D, code).filter_map(move |pos| {
      let rex = *code.get(pos.checked_sub(1)?)?;
      let modrm = *code.get(pos + 1)?;
      if rex & 0xFB != 0x48 || modrm & 0xC7 != 0x05 {
         return None;
      }
      let disp = i32::from_le_bytes(code.get(pos + 2..pos + 6)?.try_into().ok()?);
      Some((
         addr + pos - 1,
         (addr + pos + 6).checked_add_signed(disp as isize)?,
      ))
   })
}

#[cfg(test)]
mod hook_slot_tests {
   use super::*;
   use phoenix_hook::image::Segment;

   #[test]
   fn cached_slot_requires_the_original_pointer_and_reference() {
      const FUNC: usize = 0x1000;
      const SLOT: usize = 0x2000;
      // call [rip + 0xffa] from FUNC, to the pointer at SLOT.
      let code = [0xFF, 0x15, 0xFA, 0x0F, 0, 0];
      let pointer = (FUNC as u64).to_le_bytes();
      let mut image = Image {
         path:          String::new(),
         build_id:      None,
         segments:      vec![
            Segment { addr: FUNC, bytes: code.as_slice().into(), executable: true, writable: false },
            Segment { addr: SLOT, bytes: pointer.as_slice().into(), executable: false, writable: true },
         ],
         eh_frame_hdr:  None,
         arm_exidx:     None,
         pdata:         None,
         pointer_width: 8,
      };
      let slots = hook_slots(&image, FUNC).expect("indirect hook slot");
      assert_eq!(slots.len(), 1);
      assert_eq!(slots[0].address, SLOT);
      assert!(slots[0].matches(&image, FUNC));
      assert!(!slots[0].matches(&image, FUNC + 1));
      image.segments[0].bytes.owned_mut().expect("owned test image")[2] ^= 1;
      assert!(!slots[0].matches(&image, FUNC));
   }

   #[test]
   fn build_expiry_ok_requires_the_entry_shape_and_tail() {
      let mut code = vec![0u8; 0x20];
      code[..9].copy_from_slice(&[0x80, 0x7F, 0x11, 0x00, 0x74, 0x03, 0x31, 0xC0, 0xC3]);
      let image = Image {
         path:          String::new(),
         build_id:      None,
         segments:      vec![Segment {
            addr:        0x1000,
            bytes:       code.into(),
            executable:  true,
            writable:    false,
         }],
         eh_frame_hdr:  None,
         arm_exidx:     None,
         pdata:         None,
         pointer_width: 8,
      };
      let good = BuildExpiry {
         state: 0x1000,
         tail:  0x1006,
         len:   3,
      };
      assert!(build_expiry_ok(&image, &good));
      assert!(!build_expiry_ok(
         &image,
         &BuildExpiry {
            state: 0x1001,
            ..good
         }
      ));
      assert!(!build_expiry_ok(
         &image,
         &BuildExpiry {
            tail: 0x1007,
            ..good
         }
      ));
   }

   #[test]
   fn settings_visibility_handles_sysv_register_variants_and_rejects_mismatches() {
      let make_image = |bytes: Vec<u8>| Image {
         path:          String::new(),
         build_id:      None,
         segments:      vec![Segment {
            addr:        0x1000,
            bytes:       bytes.into(),
            executable:  true,
            writable:    false,
         }],
         eh_frame_hdr:  None,
         arm_exidx:     None,
         pdata:         None,
         pointer_width: 8,
      };
      // Build 2498 (`ecx`, `edx`).
      let img_2498 = make_image(vec![
         0x40, 0x0F, 0xB6, 0xCF, 0xB0, 0x01, 0x8D, 0x51, 0xF7, 0x83, 0xFA, 0x0F, 0x77,
      ]);
      assert_eq!(settings_visibility(&img_2498), Ok(0x100B));
      // Build 2.0.100825 (`edx`, `edi`).
      let img_100825 = make_image(vec![
         0x40, 0x0F, 0xB6, 0xD7, 0xB0, 0x01, 0x8D, 0x7A, 0xF7, 0x83, 0xFF, 0x0F, 0x77,
      ]);
      assert_eq!(settings_visibility(&img_100825), Ok(0x100B));
      // Mismatched `movzx ecx, dil` vs `lea edx, [edx - 9]`.
      let mismatched_lea = make_image(vec![
         0x40, 0x0F, 0xB6, 0xCF, 0xB0, 0x01, 0x8D, 0x52, 0xF7, 0x83, 0xFA, 0x0F, 0x77,
      ]);
      assert!(settings_visibility(&mismatched_lea).is_err());
      // Disallowed `rsp` (`r1 == 4`) encoding.
      let rsp_encoding = make_image(vec![
         0x40, 0x0F, 0xB6, 0xE7, 0xB0, 0x01, 0x8D, 0x54, 0xF7, 0x83, 0xFA, 0x0F, 0x77,
      ]);
      assert!(settings_visibility(&rsp_encoding).is_err());
   }

   #[test]
   fn count_helpers_verify_game_types_badge_state_and_eight_word_sret() {
      // `movzx eax, byte [r15+32h]; cmp eax, 1; je +2; cmp eax, 3; je +2; cmp eax, 4; jne +2`.
      let game_types = [
         0x41, 0x0F, 0xB6, 0x47, 0x32,
         0x83, 0xF8, 0x01, 0x74, 0x02,
         0x83, 0xF8, 0x03, 0x74, 0x02,
         0x83, 0xF8, 0x04, 0x75, 0x02,
      ];
      assert!(sorts_game_types(&game_types, 0x1000, usize::MAX));
      let mut broken = game_types;
      broken[12] = 0x02; // cmp eax, 2 instead of 3
      assert!(!sorts_game_types(&broken, 0x1000, usize::MAX));

      let badge_lines = disasm(
         &[
            0xB8, 0x02, 0x00, 0x00, 0x00, // mov eax, 2
            0x85, 0xD2,                   // test edx, edx
            0x74, 0x01,                   // je +1
            0xC3,                         // ret
         ],
         0x1000,
         usize::MAX,
      );
      assert!(returns_split_badge_lines(&badge_lines));
      let count_lines = disasm(&[0x31, 0xC0, 0xC3], 0x1000, usize::MAX);
      assert!(!returns_split_badge_lines(&count_lines));

      // 8-word sret covered by four 8-byte stores and two 16-byte SIMD stores.
      let sret_8 = [
         0x49, 0x89, 0xFE,                         // mov r14, rdi
         0x49, 0x89, 0x06,                         // mov [r14], rax
         0x49, 0x89, 0x46, 0x08,                   // mov [r14+8], rax
         0x41, 0x0F, 0x11, 0x46, 0x10,             // movups [r14+0x10], xmm0
         0x49, 0x89, 0x46, 0x20,                   // mov [r14+0x20], rax
         0x49, 0x89, 0x46, 0x28,                   // mov [r14+0x28], rax
         0x41, 0x0F, 0x11, 0x4E, 0x30,             // movups [r14+0x30], xmm1
      ];
      assert!(fills_sret_words(&sret_8, 0x1000, 8));
      assert!(!fills_sret_words(&sret_8, 0x1000, 5));
      assert!(!fills_sret_words(&sret_8[..sret_8.len() - 5], 0x1000, 8));
   }
}

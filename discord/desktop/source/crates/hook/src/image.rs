use memchr::memmem;
use std::{borrow::Cow, fmt, path::Path};
#[cfg(unix)]
use std::{
   ffi::{c_int, c_void},
   slice,
   sync::atomic::{AtomicUsize, Ordering},
};

use crate::pattern::Pattern;

/// Held across each protect, swap and restore, so a second writer on the same
/// page never records the first one's temporary protection as the page's own.
/// The page-protection cache lives inside the same lock: every read, temporary
/// write-enable, and restoration sees a consistent resting protection view.
#[cfg(unix)]
static PROTECT: std::sync::Mutex<PageProtCache> = std::sync::Mutex::new(PageProtCache::new());

#[cfg(unix)]
#[derive(Debug, Default)]
struct PageProtCache {
   /// Resting page protections from `/proc/self/maps`. Entries are invalidated
   /// when our own `mprotect` changes a page and re-populated from a fresh maps
   /// parse or from the known restored protection. We never assume external
   /// `mprotect` calls; a stale entry can only be produced by an external change
   /// we cannot observe, so callers that need a fresh view after an unknown
   /// external change must not rely on this cache surviving across that change.
   /// The constructor/install path is single-owner and holds `PROTECT` for the
   /// whole patch, which is the only supported use.
   /// Installation touches only a few dozen pages, usually one at a time.
   pages: Vec<(usize, c_int)>,
   #[cfg(test)]
   maps_reads: usize,
}

#[cfg(unix)]
impl PageProtCache {
   const fn new() -> Self {
      Self {
         pages: Vec::new(),
         #[cfg(test)]
         maps_reads: 0,
      }
   }

   #[cfg(test)]
   const fn maps_reads(&self) -> usize {
      self.maps_reads
   }

   fn resting(&self, page: usize) -> Option<c_int> {
      self
         .pages
         .iter()
         .find(|&&(addr, _)| addr == page)
         .map(|&(_, prot)| prot)
   }

   fn invalidate(&mut self, page: usize) {
      if let Some(index) = self.pages.iter().position(|&(addr, _)| addr == page) {
         self.pages.swap_remove(index);
      }
   }

   /// Only called after a miss or after invalidating a writable page.
   fn insert_resting(&mut self, page: usize, prot: c_int) {
      debug_assert!(self.resting(page).is_none());
      self.pages.push((page, prot));
   }

   /// The caller passes sorted pages. Scan maps once, stopping at the last
   /// miss. The executable normally appears in the first few lines.
   fn resting_protections(&mut self, pages: &[usize]) -> Result<Vec<(usize, c_int)>, crate::Error> {
      use std::io::{BufRead, BufReader};
      debug_assert!(pages.is_sorted());
      let read_error = |source| crate::Error::Protect { addr: 0, source };
      let mut maps = None;
      let mut line = String::new();
      let mut restore = Vec::with_capacity(pages.len());
      for &page in pages {
         let prot = if let Some(prot) = self.resting(page) {
            prot
         } else {
            let reader = if let Some(reader) = &mut maps {
               reader
            } else {
               let file = std::fs::File::open("/proc/self/maps").map_err(read_error)?;
               #[cfg(test)]
               {
                  self.maps_reads += 1;
               }
               maps.insert(BufReader::with_capacity(1024, file))
            };
            // Consecutive pages can share a mapping. Keep its line until
            // the next page falls outside the range.
            let prot = loop {
               if let Some(prot) = protection(&line, page) {
                  break prot;
               }
               line.clear();
               if reader.read_line(&mut line).map_err(read_error)? == 0 {
                  return Err(crate::Error::Unmapped { addr: page });
               }
            };
            self.insert_resting(page, prot);
            prot
         };
         restore.push((page, prot));
      }
      Ok(restore)
   }
}

#[cfg(unix)]
fn lock_protect() -> std::sync::MutexGuard<'static, PageProtCache> {
   PROTECT
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `jmp [rip]` followed by its 8-byte target.
#[cfg(target_arch = "x86_64")]
pub const ABSOLUTE_JUMP_LEN: usize = 14;

#[cfg(target_arch = "x86_64")]
pub(crate) fn absolute_jump(to: usize) -> [u8; ABSOLUTE_JUMP_LEN] {
   let mut jump = [0; ABSOLUTE_JUMP_LEN];
   jump[..2].copy_from_slice(&[0xFF, 0x25]);
   jump[6..].copy_from_slice(&to.to_le_bytes());
   jump
}

/// `len` fresh read-write bytes, near `at` when the kernel can. The caller
/// fills them and makes them executable.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) fn alloc_exec(at: usize, len: usize) -> Option<usize> {
   // SAFETY: asks for a fresh anonymous mapping that replaces nothing.
   let page = unsafe {
      libc::mmap(
         at as *mut c_void,
         len,
         libc::PROT_READ | libc::PROT_WRITE,
         libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
         -1,
         0,
      )
   };
   (page != libc::MAP_FAILED).then_some(page as usize)
}

const NT_GNU_BUILD_ID: u32 = 3;
#[cfg(unix)]
const PF_X: u32 = 1;
#[cfg(unix)]
const PF_W: u32 = 2;
#[cfg(unix)]
const PF_R: u32 = 4;
/// The `NT_GNU_BUILD_ID` note of an ELF module, 1 to 32 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BuildId {
   len: u8,
   bytes: [u8; 32],
}

impl BuildId {
   #[must_use]
   pub fn from_bytes(id: &[u8]) -> Option<Self> {
      if id.is_empty() || id.len() > 32 {
         return None;
      }
      let mut bytes = [0; 32];
      bytes[..id.len()].copy_from_slice(id);
      Some(Self {
         len: u8::try_from(id.len()).ok()?,
         bytes,
      })
   }

   #[must_use]
   pub fn as_bytes(&self) -> &[u8] {
      &self.bytes[..usize::from(self.len)]
   }

   /// Reads the GNU build ID out of the contents of a `PT_NOTE` segment.
   #[must_use]
   pub fn from_notes(mut notes: &[u8]) -> Option<Self> {
      let word = |bytes: &[u8], at: usize| -> Option<u32> {
         Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
      };
      let align4 = |len: u32| (len as usize).next_multiple_of(4);
      while notes.len() >= 12 {
         let (name_len, desc_len, kind) = (word(notes, 0)?, word(notes, 4)?, word(notes, 8)?);
         let name = notes.get(12..12 + name_len as usize)?;
         let desc_at = 12 + align4(name_len);
         let desc = notes.get(desc_at..desc_at + desc_len as usize)?;
         if kind == NT_GNU_BUILD_ID && name == b"GNU\0" {
            return Self::from_bytes(desc);
         }
         notes = notes.get(desc_at + align4(desc_len)..)?;
      }
      None
   }
}

impl fmt::Display for BuildId {
   fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
      self
         .as_bytes()
         .iter()
         .try_for_each(|byte| write!(formatter, "{byte:02x}"))
   }
}

impl fmt::Debug for BuildId {
   fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
      write!(formatter, "BuildId({self})")
   }
}

/// The bytes of a segment, viewed on each access.
///
/// A live module keeps only its address and length: the loader patches that
/// memory later, so no slice may stay borrowed across a write. An offline
/// image owns or borrows its file bytes as before.
#[derive(Clone)]
pub struct SegmentBytes<'a> {
   mapped: Option<(usize, usize)>,
   file: Cow<'a, [u8]>,
}

impl SegmentBytes<'_> {
   /// The byte length of this segment without materializing a live slice.
   #[must_use]
   pub fn len(&self) -> usize {
      self.mapped
         .map_or(self.file.len(), |(_, len)| len)
   }

   /// Whether this segment has no bytes.
   #[must_use]
   pub fn is_empty(&self) -> bool {
      self.len() == 0
   }

   /// Read `len` bytes at the live address `addr` on each access.
   ///
   /// # Safety
   ///
   /// The checked, readable mapping must stay live, and all slice views must
   /// end before a patch or host write to the same bytes.
   const unsafe fn mapped(addr: usize, len: usize) -> Self {
      Self {
         mapped: Some((addr, len)),
         file: Cow::Borrowed(&[]),
      }
   }

   /// The writable copy of an offline image, for relocation. A live module
   /// has none: its writes go through [`Image::write_code`].
   pub fn owned_mut(&mut self) -> Option<&mut [u8]> {
      if self.mapped.is_some() {
         return None;
      }
      Some(self.file.to_mut())
   }
}

impl std::ops::Deref for SegmentBytes<'_> {
   type Target = [u8];

   fn deref(&self) -> &Self::Target {
      if let Some((addr, len)) = self.mapped {
         if len == 0 || addr == 0 {
            return &[];
         }
         // SAFETY: a live module stays mapped for the image's lifetime. The
         // slice ends before the loader writes the page.
         unsafe { slice::from_raw_parts(addr as *const u8, len) }
      } else {
         &self.file
      }
   }
}

impl<'a> From<Cow<'a, [u8]>> for SegmentBytes<'a> {
   fn from(file: Cow<'a, [u8]>) -> Self {
      Self { mapped: None, file }
   }
}

impl<'a> From<&'a [u8]> for SegmentBytes<'a> {
   fn from(file: &'a [u8]) -> Self {
      Cow::Borrowed(file).into()
   }
}

impl From<Vec<u8>> for SegmentBytes<'_> {
   fn from(file: Vec<u8>) -> Self {
      Self {
         mapped: None,
         file: Cow::Owned(file),
      }
   }
}

/// One readable `PT_LOAD` segment at its runtime address.
pub struct Segment<'a> {
   pub addr: usize,
   pub bytes: SegmentBytes<'a>,
   pub executable: bool,
   pub writable: bool,
}

impl Segment<'_> {
   #[must_use]
   pub fn contains(&self, addr: usize) -> bool {
      addr
         .checked_sub(self.addr)
         .is_some_and(|offset| offset < self.bytes.len())
   }

   fn covers_live(&self, addr: usize, len: usize) -> bool {
      let Some((start, size)) = self.bytes.mapped else {
         return false;
      };
      addr
         .checked_sub(start)
         .and_then(|offset| offset.checked_add(len))
         .is_some_and(|end| end <= size)
   }
}

/// A loaded ELF module or an offline ELF binary, mapped with its relative
/// relocations applied so pointer slots hold the addresses code would see.
pub struct Image<'a> {
   pub path: String,
   pub build_id: Option<BuildId>,
   pub segments: Vec<Segment<'a>>,
   /// Address of `.eh_frame_hdr`, from `PT_GNU_EH_FRAME`.
   pub eh_frame_hdr: Option<usize>,
   /// Width of a pointer in this image, 4 for 32-bit and 8 for 64-bit. A file
   /// parsed offline keeps the target's width, not the host's.
   pub pointer_width: usize,
}

#[cfg(unix)]
fn protect(page: usize, page_size: usize, prot: c_int) -> std::io::Result<()> {
   // SAFETY: mprotect validates the addresses and never dereferences Rust
   // data. Callers only change pages they can patch under quiescence.
   if unsafe { libc::mprotect(page as *mut c_void, page_size, prot) } == 0 {
      Ok(())
   } else {
      Err(std::io::Error::last_os_error())
   }
}

#[cfg(unix)]
fn restore_pages(
   cache: &mut PageProtCache,
   pages: &[(usize, c_int)],
   page_size: usize,
   state: &'static str,
) -> Result<(), crate::Error> {
   let mut result = Ok(());
   for &(addr, prot) in pages {
      if let Err(source) = protect(addr, page_size, prot) {
         // The page may be left writable or in an unknown protection state.
         // Drop the cached resting protection so the next patch re-reads maps
         // instead of trusting a stale value.
         cache.invalidate(addr);
         if result.is_ok() {
            result = Err(crate::Error::Restore {
               addr,
               state,
               source,
            });
         }
      } else {
         cache.insert_resting(addr, prot);
      }
   }
   result
}

/// # Safety
///
/// The caller holds `PROTECT` since before looking up permissions. All slots
/// are mapped, aligned, and unborrowed for the duration of the write. The cache
/// is only updated for our own `mprotect` calls under that lock.
#[cfg(unix)]
unsafe fn swap_protected(
   cache: &mut PageProtCache,
   writes: &[(usize, usize)],
   page_size: usize,
   restore: &[(usize, c_int)],
) -> Result<Vec<usize>, crate::Error> {
   let mut previous = Vec::with_capacity(writes.len());
   for (done, &(addr, prot)) in restore.iter().enumerate() {
      // Write without execute permission. The constructor patches before the
      // host starts its threads; the resting protection returns afterwards.
      let write_prot = (prot | libc::PROT_WRITE) & !libc::PROT_EXEC;
      if let Err(source) = protect(addr, page_size, write_prot) {
         restore_pages(cache, &restore[..done], page_size, "patch not applied")?;
         return Err(crate::Error::Protect { addr, source });
      }
      // The page is temporarily writable. Remove its resting entry so a nested
      // or concurrent lookup cannot observe stale resting protection; restore
      // repopulates the known resting value after our own mprotect succeeds.
      cache.invalidate(addr);
   }
   for &(slot, value) in writes {
      // SAFETY: the caller guarantees aligned, unborrowed slots, now writable.
      previous
         .push(unsafe { AtomicUsize::from_ptr(slot as *mut usize) }.swap(value, Ordering::AcqRel));
   }
   restore_pages(cache, restore, page_size, "patch applied")?;
   Ok(previous)
}

#[cfg(unix)]
impl Image<'static> {
   /// The executable load segments reported by `dl_iterate_phdr`.
   ///
   /// # Safety
   ///
   /// No thread may write over any borrowed segment bytes; scans and patches
   /// must not overlap. `path` names the main executable for the cache key.
   #[must_use]
   pub unsafe fn main_executable(path: String) -> Option<Self> {
      #[allow(
         clippy::cast_possible_truncation,
         reason = "ElfW(Addr) is pointer-sized, so these casts are lossless on every target"
      )]
      unsafe extern "C" fn visit(
         info: *mut libc::dl_phdr_info,
         _size: usize,
         out: *mut c_void,
      ) -> c_int {
         // SAFETY: the loader passes a valid info record, and `out` is the
         // image on the caller's stack. Stop after the first record (the main
         // executable on Linux) rather than borrowing unloadable modules.
         let (info, image) = unsafe { (&*info, &mut *out.cast::<Image<'static>>()) };
         let bias = info.dlpi_addr as usize;
         let headers = if info.dlpi_phdr.is_null() {
            &[][..]
         } else {
            // SAFETY: the loader reports dlpi_phnum headers at dlpi_phdr.
            unsafe { slice::from_raw_parts(info.dlpi_phdr, usize::from(info.dlpi_phnum)) }
         };
         for header in headers {
            let Some(addr) = bias.checked_add(header.p_vaddr as usize) else {
               continue;
            };
            let len = header.p_memsz as usize;
            if len == 0 || addr == 0 || len > isize::MAX as usize || addr.checked_add(len).is_none()
            {
               continue;
            }
            match header.p_type {
               libc::PT_LOAD if header.p_flags & PF_R != 0 => {
                  image.segments.push(Segment {
                     addr,
                     // SAFETY: a checked readable PT_LOAD span, covered by
                     // this function's module-lifetime and quiescence contract.
                     bytes: unsafe { SegmentBytes::mapped(addr, len) },
                     executable: header.p_flags & PF_X != 0,
                     writable: header.p_flags & PF_W != 0,
                  });
               },
               libc::PT_GNU_EH_FRAME => image.eh_frame_hdr = Some(addr),
               _ => {},
            }
         }
         // PT_NOTE is metadata, not a separate readable mapping. Read only
         // file-backed note bytes that fit in a readable load segment.
         image.build_id = headers
            .iter()
            .filter(|header| header.p_type == libc::PT_NOTE)
            .find_map(|header| {
               let addr = bias.checked_add(header.p_vaddr as usize)?;
               let len = header.p_filesz as usize;
               BuildId::from_notes(image.read(addr, len)?)
            });
         1
      }

      let mut image = Self {
         path,
         build_id: None,
         segments: Vec::new(),
         eh_frame_hdr: None,
         pointer_width: size_of::<usize>(),
      };
      // SAFETY: `visit` only touches `image` during the call.
      unsafe { libc::dl_iterate_phdr(Some(visit), (&raw mut image).cast()) };
      (!image.segments.is_empty()).then_some(image)
   }
}

#[cfg(unix)]
impl Image<'static> {
   /// Writes each `(slot, value)` pair into this module's mapped memory and
   /// returns the values the slots held. Pages under `PT_GNU_RELRO` are made
   /// writable for the write and get their protection back afterwards.
   ///
   /// # Safety
   ///
   /// Every slot is a pointer-aligned word in the live module. No thread
   /// reads a slot while it is written, and no slice view aliases the write.
   pub unsafe fn swap_words(&self, writes: &[(usize, usize)]) -> Result<Vec<usize>, crate::Error> {
      let mut cache = lock_protect();
      // SAFETY: forwarded from the caller, under the patch lock.
      unsafe { self.swap_words_locked(&mut cache, writes) }
   }

   unsafe fn swap_words_locked(
      &self,
      cache: &mut PageProtCache,
      writes: &[(usize, usize)],
   ) -> Result<Vec<usize>, crate::Error> {
      let width = size_of::<usize>();
      for &(slot, _) in writes {
         if !slot.is_multiple_of(width)
            || !self
               .segments
               .iter()
               .any(|segment| segment.covers_live(slot, width))
         {
            return Err(crate::Error::Unmapped { addr: slot });
         }
      }
      // SAFETY: checked to be aligned words inside live segments, and the
      // entry points hold the lock through merge, protection, and restoration.
      unsafe { swap_words_locked(cache, writes) }
   }
}

#[cfg(unix)]
unsafe fn swap_words_locked(
   cache: &mut PageProtCache,
   writes: &[(usize, usize)],
) -> Result<Vec<usize>, crate::Error> {
   if writes.is_empty() {
      return Ok(Vec::new());
   }
   // SAFETY: sysconf has no preconditions.
   let page_size = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096);
   if page_size == 0 || !page_size.is_power_of_two() {
      return Err(crate::Error::Protect {
         addr: 0,
         source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad page size"),
      });
   }
   let mut pages = writes
      .iter()
      .map(|&(slot, _)| slot & !(page_size - 1))
      .collect::<Vec<usize>>();
   pages.sort_unstable();
   pages.dedup();

   let restore = cache.resting_protections(&pages)?;
   // SAFETY: forwarded from the caller, and `restore` holds each slot's page.
   unsafe { swap_protected(cache, writes, page_size, &restore) }
}

#[cfg(unix)]
/// Protection of the mapping holding `addr`, from `/proc/self/maps`.
fn protection(line: &str, addr: usize) -> Option<c_int> {
   let mut fields = line.split_ascii_whitespace();
   let (start, end) = fields.next()?.split_once('-')?;
   let range = usize::from_str_radix(start, 16).ok()?..usize::from_str_radix(end, 16).ok()?;
   let perms = fields.next()?.as_bytes();
   range.contains(&addr).then(|| {
      [
         (b'r', libc::PROT_READ),
         (b'w', libc::PROT_WRITE),
         (b'x', libc::PROT_EXEC),
      ]
      .iter()
      .zip(perms)
      .filter(|((flag, _), perm)| flag == *perm)
      .fold(libc::PROT_NONE, |prot, ((_, bit), _)| prot | bit)
   })
}

#[cfg(unix)]
impl Image<'static> {
   /// Overwrites `bytes.len()` bytes at `addr` in this module, through
   /// [`Self::swap_words`] on the aligned words they cover.
   ///
   /// # Safety
   ///
   /// No thread runs the bytes or reads any aligned word being written, and
   /// no scan slice aliases those words.
   pub unsafe fn write_code(&self, addr: usize, bytes: &[u8]) -> Result<(), crate::Error> {
      // SAFETY: forwarded from the caller.
      unsafe { self.write_code_batch(&[(addr, bytes)]) }
   }

   /// Overwrites multiple code ranges under one protection change. Every
   /// affected page must be writable before any bytes are changed. Later
   /// ranges take precedence within overlapping words.
   ///
   /// # Safety
   ///
   /// No thread runs the bytes or reads any aligned word being written, and
   /// no scan slice aliases those words.
   pub unsafe fn write_code_batch(&self, patches: &[(usize, &[u8])]) -> Result<(), crate::Error> {
      const WORD: usize = size_of::<usize>();
      let mut cache = lock_protect();
      let mut writes: Vec<(usize, usize)> = Vec::new();
      for &(addr, bytes) in patches {
         if bytes.is_empty() {
            continue;
         }
         let end = addr
            .checked_add(bytes.len())
            .ok_or(crate::Error::Unmapped { addr })?;
         let span = addr..end;
         let earlier = writes.len();
         for word in (span.start & !(WORD - 1)..span.end).step_by(WORD) {
            let prior = writes[..earlier].iter_mut().find(|(slot, _)| *slot == word);
            let mut current: [u8; WORD] = if let Some((_, value)) = &prior {
               value.to_le_bytes()
            } else {
               self
                  .read(word, WORD)
                  .and_then(|current| current.try_into().ok())
                  .ok_or(crate::Error::Unmapped { addr: word })?
            };
            for (at, byte) in (word..).zip(&mut current) {
               if span.contains(&at) {
                  *byte = bytes[at - span.start];
               }
            }
            let value = usize::from_le_bytes(current);
            if let Some((_, slot)) = prior {
               *slot = value;
            } else {
               writes.push((word, value));
            }
         }
      }
      // SAFETY: aligned words in this module, under the caller's guarantee.
      unsafe { self.swap_words_locked(&mut cache, &writes) }.map(drop)
   }

   /// Redirects an entry and calls `publish` with its RX trampoline before
   /// installing the jump. The displaced instructions must be relocatable.
   ///
   /// # Safety
   ///
   /// `detour` has the function's exact ABI. No thread executes or reads any
   /// word being written, including via a scan view. `publish` must not panic
   /// or call the patched function.
   #[cfg(target_arch = "x86_64")]
   pub unsafe fn hook_entry_with<F: FnOnce(usize)>(
      &self,
      addr: usize,
      prologue: Pattern,
      prologue_len: usize,
      detour: usize,
      publish: F,
   ) -> Result<usize, crate::Error> {
      let refuse = |message| crate::Error::Attach {
         target: addr,
         message,
      };
      let resume = addr
         .checked_add(prologue_len)
         .ok_or(crate::Error::Unmapped { addr })?;
      if !self.segments.iter().any(|segment| {
         segment.executable && segment.covers_live(addr, prologue_len.saturating_add(1))
      }) || !self
         .function_bounds(addr)
         .is_some_and(|(start, end)| addr == start && resume < end)
      {
         return Err(refuse("the patch does not fit inside a live function"));
      }
      let displaced = self
         .read(addr, prologue_len)
         .ok_or(crate::Error::Unmapped { addr })?;
      if prologue_len < ABSOLUTE_JUMP_LEN || !prologue.matches_at(displaced) {
         return Err(refuse("the prologue does not match"));
      }
      if !crate::x86::relocatable(displaced, addr) {
         return Err(refuse(
            "the prologue does not end on an instruction, or moves badly",
         ));
      }
      let mut code = displaced.to_vec();
      code.extend(absolute_jump(resume));
      let trampoline =
         alloc_exec(0, code.len()).ok_or_else(|| refuse("no memory for the trampoline"))?;
      // SAFETY: `trampoline` holds `code.len()` writable bytes.
      unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), trampoline as *mut u8, code.len()) };
      // The trampoline is mapped writable only while it is filled.
      #[cfg(target_os = "linux")]
      // SAFETY: the freshly filled page is ours and no longer needs writes.
      if unsafe {
         libc::mprotect(
            trampoline as *mut c_void,
            code.len(),
            libc::PROT_READ | libc::PROT_EXEC,
         )
      } != 0
      {
         // SAFETY: the mapping is ours.
         unsafe { libc::munmap(trampoline as *mut c_void, code.len()) };
         return Err(refuse("the trampoline could not be made executable"));
      }
      publish(trampoline);
      // SAFETY: forwarded from the caller.
      // `publish` may have stored the trampoline; leaking the one page on a
      // failed patch is safer than leaving a published pointer dangling.
      unsafe { self.write_code(addr, &absolute_jump(detour)) }?;
      Ok(trampoline)
   }
}

impl Image<'_> {
   #[must_use]
   pub fn file_name(&self) -> &str {
      Path::new(&self.path)
         .file_name()
         .and_then(|name| name.to_str())
         .unwrap_or(&self.path)
   }

   /// Addresses in executable segments where `pattern` matches.
   #[must_use]
   pub fn scan(&self, pattern: Pattern) -> Vec<usize> {
      self
         .segments
         .iter()
         .filter(|segment| segment.executable)
         .flat_map(|segment| {
            pattern
               .find_in(&segment.bytes)
               .into_iter()
               .map(|offset| segment.addr + offset)
         })
         .collect()
   }

   /// `(field, target)` for each 32-bit displacement in executable segments
   /// that points into `targets` relative to its own end, as in x86-64
   /// RIP-relative `lea`, `mov` and `call`. Every offset is tried, so a hit
   /// can be noise, and an instruction with an immediate after its
   /// displacement is missed. Disassemble around a hit to confirm it.
   #[must_use]
   pub fn rip_refs(&self, targets: std::ops::Range<usize>) -> Vec<(usize, usize)> {
      let mut found = Vec::new();
      for segment in self.segments.iter().filter(|segment| segment.executable) {
         for (offset, window) in segment.bytes.windows(4).enumerate() {
            let rel = i32::from_le_bytes([window[0], window[1], window[2], window[3]]);
            let field = segment.addr + offset;
            if let Some(target) = (field + 4).checked_add_signed(rel as isize)
               && targets.contains(&target)
            {
               found.push((field, target));
            }
         }
      }
      found
   }

   /// Addresses of `needle` in any segment. Linkers often merge `.rodata` into
   /// the executable segment, so strings are searched everywhere.
   #[must_use]
   pub fn find_bytes(&self, needle: &[u8]) -> Vec<usize> {
      self.find_in(needle, |_| true)
   }

   /// [`Image::find_bytes`], lazily in address order, so a caller can stop at
   /// the first hit it accepts instead of scanning (and faulting in) the rest.
   pub fn find_bytes_iter<'a>(&'a self, needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
      self.segments.iter().flat_map(move |segment| {
         memmem::find_iter(&segment.bytes, needle).map(move |offset| segment.addr + offset)
      })
   }

   /// Pointer-aligned slots in non-executable segments that hold `target`.
   #[must_use]
   pub fn pointers_to(&self, target: usize) -> Vec<usize> {
      let width = self.pointer_width;
      self
         .find_in(&target.to_le_bytes()[..width], |segment| {
            !segment.executable
         })
         .into_iter()
         .filter(|slot| slot % width == 0)
         .collect()
   }

   fn find_in(&self, needle: &[u8], keep: impl Fn(&Segment<'_>) -> bool) -> Vec<usize> {
      self
         .segments
         .iter()
         .filter(|segment| keep(segment))
         .flat_map(|segment| {
            memmem::find_iter(&segment.bytes, needle).map(|offset| segment.addr + offset)
         })
         .collect()
   }

   #[must_use]
   pub fn read(&self, addr: usize, len: usize) -> Option<&[u8]> {
      let segment = self
         .segments
         .iter()
         .find(|segment| segment.contains(addr))?;
      let offset = addr - segment.addr;
      segment.bytes.get(offset..offset.checked_add(len)?)
   }

   #[must_use]
   pub fn read_usize(&self, addr: usize) -> Option<usize> {
      let bytes = self.read(addr, self.pointer_width)?;
      let mut word = [0u8; 8];
      word[..bytes.len()].copy_from_slice(bytes);
      usize::try_from(u64::from_le_bytes(word)).ok()
   }

   #[must_use]
   pub fn read_u32(&self, addr: usize) -> Option<u32> {
      Some(u32::from_le_bytes(self.read(addr, 4)?.try_into().ok()?))
   }

   #[must_use]
   pub fn is_code(&self, addr: usize) -> bool {
      self
         .segments
         .iter()
         .any(|segment| segment.executable && segment.contains(addr))
   }

   /// Whether an unwind table starts a function at `addr`. Linkers often put
   /// `.rodata` in the executable segment, so [`Image::is_code`] alone accepts
   /// pointers to strings. Images without a search table fall back to it.
   #[must_use]
   pub fn is_function(&self, addr: usize) -> bool {
      if self.eh_frame_hdr.is_none() {
         return self.is_code(addr);
      }
      self.function_containing(addr) == Some(addr)
   }

   /// Start of the last function at or below `addr` in the `.eh_frame_hdr`
   /// unwind table. The table holds starts only, so an address past a
   /// function's end still maps to it.
   #[must_use]
   pub fn function_containing(&self, addr: usize) -> Option<usize> {
      self.eh_frame_entry(addr).map(|(start, _)| start)
   }

   /// Exact `[start, end)` bounds of the function containing `addr`, from the
   /// FDE `.eh_frame_hdr` points at.
   #[must_use]
   pub fn function_bounds(&self, addr: usize) -> Option<(usize, usize)> {
      let (start, fde) = self.eh_frame_entry(addr)?;
      let end = start.checked_add(self.fde_range(fde, start)?)?;
      (addr < end).then_some((start, end))
   }

   /// `(start, fde)` of the last `.eh_frame_hdr` search table entry at or below
   /// `addr`.
   fn eh_frame_entry(&self, addr: usize) -> Option<(usize, usize)> {
      const UDATA4: u8 = 0x03;
      const SDATA4: u8 = 0x0B;
      const DATAREL_SDATA4: u8 = 0x3B;
      let hdr = self.eh_frame_hdr?;
      let &[1, frame_encoding, UDATA4, DATAREL_SDATA4] = self.read(hdr, 4)? else {
         return None;
      };
      if !matches!(frame_encoding & 0x0F, UDATA4 | SDATA4) {
         return None;
      }
      let word = |at: usize| Some(i32::from_ne_bytes(self.read(at, 4)?.try_into().ok()?));
      let field = |at: usize| word(at).and_then(|rel| hdr.checked_add_signed(rel as isize));
      let count = usize::try_from(word(hdr + 8)?).ok()?;
      let start = |index: usize| field(hdr + 12 + index * 8);
      let index = last_at_or_below(count, start, addr)?;
      Some((start(index)?, field(hdr + 16 + index * 8)?))
   }

   /// The `pc_range` of the FDE at `fde`, in the pointer encoding its CIE's
   /// `R` augmentation names. Its `pc_begin` must decode to `start`.
   fn fde_range(&self, fde: usize, start: usize) -> Option<usize> {
      let cie = (fde + 4).checked_sub(self.read_u32(fde + 4)? as usize)?;
      if self.read_u32(cie)? >= 0xFFFF_FFF0 || self.read_u32(cie + 4)? != 0 {
         return None;
      }
      let mut at = cie + 9;
      let augmentation = self.read(cie + 9, 16)?;
      let augmentation = &augmentation[..augmentation.iter().position(|&b| b == 0)?];
      at += augmentation.len() + 1;
      self.uleb(&mut at)?; // code alignment
      self.uleb(&mut at)?; // data alignment
      if self.read(cie + 8, 1)? == [1] {
         at += 1;
      } else {
         self.uleb(&mut at)?;
      }
      let mut encoding = 0; // DW_EH_PE_absptr
      if augmentation.first() == Some(&b'z') {
         self.uleb(&mut at)?;
         for &kind in &augmentation[1..] {
            if kind == b'S' {
               continue;
            }
            let enc = self.read(at, 1)?[0];
            at += 1;
            match kind {
               b'R' => encoding = enc,
               b'L' => {},
               b'P' => at += pointer_size(enc, self.pointer_width)?,
               _ => return None,
            }
         }
      }
      let size = pointer_size(encoding, self.pointer_width)?;
      let read = |at: usize| -> Option<i64> {
         let bytes = self.read(at, size)?;
         let mut word = [0u8; 8];
         word[..size].copy_from_slice(bytes);
         let raw = i64::from_le_bytes(word);
         // DW_EH_PE_sdata*
         Some(if encoding & 0x08 != 0 && size < 8 {
            raw << (64 - size * 8) >> (64 - size * 8)
         } else {
            raw
         })
      };
      let begin = match encoding & 0x70 {
         0x00 => usize::try_from(read(fde + 8)?).ok()?,
         0x10 => (fde + 8).checked_add_signed(isize::try_from(read(fde + 8)?).ok()?)?,
         _ => return None,
      };
      (begin == start).then_some(usize::try_from(read(fde + 8 + size)?).ok()?)
   }

   /// The ULEB128 at `*at`, moving `at` past it.
   fn uleb(&self, at: &mut usize) -> Option<usize> {
      let (mut value, mut shift) = (0usize, 0);
      loop {
         let byte = self.read(*at, 1)?[0];
         *at += 1;
         value |= usize::from(byte & 0x7F).checked_shl(shift)?;
         shift += 7;
         if byte & 0x80 == 0 {
            return Some(value);
         }
      }
   }
}

/// Bytes a `DW_EH_PE_*` pointer encoding takes.
const fn pointer_size(encoding: u8, pointer_width: usize) -> Option<usize> {
   match encoding & 0x0F {
      0x00 => Some(pointer_width),
      0x02 | 0x0A => Some(2),
      0x03 | 0x0B => Some(4),
      0x04 | 0x0C => Some(8),
      _ => None,
   }
}

/// Index of the last of `count` ascending function starts at or below `addr`.
fn last_at_or_below(
   count: usize,
   start: impl Fn(usize) -> Option<usize>,
   addr: usize,
) -> Option<usize> {
   let (mut low, mut high) = (0, count);
   while low < high {
      let mid = low + (high - low) / 2;
      if start(mid)? <= addr {
         low = mid + 1;
      } else {
         high = mid;
      }
   }
   low.checked_sub(1)
}

#[cfg(test)]
mod tests {
   use super::*;

   #[cfg(unix)]
   #[test]
   fn code_batch_checks_all_words_before_writing() {
      const WORD: usize = size_of::<usize>();
      let mut backing = [0usize; 2];
      let addr = backing.as_mut_ptr() as usize;
      let image = Image {
         path: String::new(),
         build_id: None,
         segments: vec![Segment {
            addr,
            // SAFETY: this test owns both aligned words for the image's life.
            bytes: unsafe { SegmentBytes::mapped(addr, WORD * 2) },
            executable: false,
            writable: true,
         }],
         eh_frame_hdr: None,
         pointer_width: WORD,
      };
      // SAFETY: no other thread or borrow can access the test words.
      unsafe {
         assert!(
            image
               .write_code_batch(&[(addr + 1, &[1, 2]), (addr + WORD * 2, &[3])])
               .is_err()
         );
         assert_eq!(image.read(addr, WORD * 2), Some(&[0; WORD * 2][..]));
         image
            .write_code_batch(&[(addr + 1, &[1, 2]), (addr + 2, &[9]), (addr + WORD, &[3])])
            .unwrap();
      }
      let mut expected = [0; WORD * 2];
      expected[1] = 1;
      expected[2] = 9;
      expected[WORD] = 3;
      assert_eq!(image.read(addr, WORD * 2), Some(&expected[..]));
   }

   #[test]
   fn function_bounds_read_the_fde_range() {
      let mut bytes = vec![0u8; 0x100];
      let mut put = |at: usize, data: &[u8]| bytes[at..at + data.len()].copy_from_slice(data);
      // `.eh_frame_hdr` at 0x1000 with one entry: the function at 0x2000 and
      // its FDE at 0x1040, both relative to the header.
      put(0x00, &[1, 0x1B, 0x03, 0x3B, 0, 0, 0, 0, 1, 0, 0, 0]);
      put(0x0C, &0x1000_i32.to_le_bytes());
      put(0x10, &0x40_i32.to_le_bytes());
      // CIE at 0x1020: version 1, "zR", code 1, data -8, return register 16,
      // pointers `pcrel | sdata4`.
      put(
         0x20,
         &[
            0x10, 0, 0, 0, 0, 0, 0, 0, 1, b'z', b'R', 0, 1, 0x78, 0x10, 1, 0x1B,
         ],
      );
      // FDE at 0x1040: its CIE 0x24 bytes back, `pc_begin` relative to itself
      // and a `pc_range` of 0x80.
      put(0x40, &[0x14, 0, 0, 0, 0x24, 0, 0, 0]);
      put(0x48, &(0x2000_i32 - 0x1048).to_le_bytes());
      put(0x4C, &0x80_u32.to_le_bytes());
      let image = Image {
         path: String::new(),
         build_id: None,
         segments: vec![Segment {
            addr: 0x1000,
            bytes: bytes.into(),
            executable: false,
            writable: false,
         }],
         eh_frame_hdr: Some(0x1000),
         pointer_width: 8,
      };
      assert_eq!(image.function_bounds(0x2010), Some((0x2000, 0x2080)));
      assert_eq!(image.function_bounds(0x2080), None);
      assert_eq!(image.function_containing(0x2080), Some(0x2000));
   }

   #[cfg(unix)]
   #[test]
   fn page_protections_reuse_one_mapping_across_hits_and_misses() {
      let size = page_size();
      let backing = vec![0_u8; size * 4];
      let first = (backing.as_ptr() as usize).next_multiple_of(size);
      let pages = [first, first + size, first + 2 * size];
      let mut cache = PageProtCache::new();
      let middle = cache.resting_protections(&pages[1..2]).unwrap();
      let batch = cache.resting_protections(&pages).unwrap();
      assert_eq!(batch[1], middle[0]);
      assert_eq!(
         batch,
         pages.map(|page| (page, libc::PROT_READ | libc::PROT_WRITE))
      );
      assert_eq!(cache.maps_reads(), 2);
      assert_eq!(cache.resting_protections(&pages).unwrap(), batch);
      assert_eq!(cache.maps_reads(), 2);
      cache.invalidate(first);
      assert_eq!(cache.resting(first), None);
      assert_eq!(cache.resting(pages[2]), Some(batch[2].1));
   }

   #[cfg(unix)]
   #[test]
   fn page_protection_cache_hits_same_page() {
      const WORD: usize = size_of::<usize>();
      let mut backing = [0usize; 2];
      let addr = backing.as_mut_ptr() as usize;
      let image = Image {
         path: String::new(),
         build_id: None,
         segments: vec![Segment {
            addr,
            // SAFETY: this test owns both aligned words for the image's life.
            bytes: unsafe { SegmentBytes::mapped(addr, WORD * 2) },
            executable: false,
            writable: true,
         }],
         eh_frame_hdr: None,
         pointer_width: WORD,
      };
      let mut cache = lock_protect();
      cache.pages.clear();
      let before = cache.maps_reads();
      // SAFETY: no other thread or borrow can access the test words.
      unsafe {
         image.swap_words_locked(&mut cache, &[(addr, 1)]).unwrap();
         image
            .swap_words_locked(&mut cache, &[(addr + WORD, 2)])
            .unwrap();
      }
      assert_eq!(
         cache.maps_reads(),
         before + 1,
         "same-page writes should reuse cached protection"
      );
      assert_eq!(backing, [1, 2]);
   }

   #[cfg(unix)]
   #[test]
   fn page_protection_cache_invalidated_after_own_mprotect() {
      const WORD: usize = size_of::<usize>();
      let mut backing = [0usize; 1];
      let addr = backing.as_mut_ptr() as usize;
      let image = Image {
         path: String::new(),
         build_id: None,
         segments: vec![Segment {
            addr,
            // SAFETY: this test owns the word for the image's life.
            bytes: unsafe { SegmentBytes::mapped(addr, WORD) },
            executable: false,
            writable: true,
         }],
         eh_frame_hdr: None,
         pointer_width: WORD,
      };
      let mut cache = lock_protect();
      cache.pages.clear();
      let page = addr & !(page_size() - 1);
      let before = cache.maps_reads();
      // SAFETY: no other thread or borrow can access the test word.
      unsafe {
         image.swap_words_locked(&mut cache, &[(addr, 7)]).unwrap();
      }
      assert_eq!(cache.maps_reads(), before + 1);
      assert_eq!(
         cache.resting(page),
         Some(libc::PROT_READ | libc::PROT_WRITE)
      );
      // Simulate our own protection change completing: the next lookup must not
      // trust a stale resting value if it was invalidated.
      cache.invalidate(page);
      let before = cache.maps_reads();
      // SAFETY: no other thread or borrow can access the test word.
      unsafe {
         image.swap_words_locked(&mut cache, &[(addr, 9)]).unwrap();
      }
      assert_eq!(
         cache.maps_reads(),
         before + 1,
         "invalidated page must be re-read"
      );
      assert_eq!(
         cache.resting(page),
         Some(libc::PROT_READ | libc::PROT_WRITE)
      );
      assert_eq!(backing[0], 9);
   }

   #[cfg(unix)]
   #[test]
   // The cache guard is the object under test; holding it for the whole test is intentional.
   #[allow(clippy::significant_drop_tightening)]
   fn failed_restore_invalidates_the_cached_protection() {
      let mut cache = lock_protect();
      cache.pages.clear();
      // Address 0 is never mapped, so this restore's mprotect must fail.
      let page = 0;
      cache.insert_resting(page, libc::PROT_READ);
      let err = restore_pages(&mut cache, &[(page, libc::PROT_READ)], page_size(), "test")
         .expect_err("an unmapped page cannot be restored");
      assert!(matches!(
         err,
         crate::Error::Restore {
            addr: 0,
            state: "test",
            ..
         }
      ));
      assert!(
         cache.resting(page).is_none(),
         "a failed restore drops the cached value"
      );
   }

   #[cfg(unix)]
   #[test]
   // The cache guard is the object under test; holding it for the whole test is intentional.
   #[allow(clippy::significant_drop_tightening)]
   fn page_protection_cache_misses_unknown_mapping() {
      let mut cache = lock_protect();
      cache.pages.clear();
      let before = cache.maps_reads();
      let page = unmapped_page();
      let err = cache.resting_protections(&[page]);
      assert!(matches!(err, Err(crate::Error::Unmapped { addr }) if addr == page));
      assert_eq!(
         cache.maps_reads(),
         before + 1,
         "unknown mapping should parse maps once"
      );
      assert!(cache.resting(page).is_none());
   }

   #[cfg(unix)]
   fn unmapped_page() -> usize {
      let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
      let page = page_size();
      let mut cursor = page;
      for line in maps.lines() {
         let mut fields = line.split_ascii_whitespace();
         let Some(range) = fields.next() else { continue };
         let Some((start, end)) = range.split_once('-') else {
            continue;
         };
         let Ok(start) = usize::from_str_radix(start, 16) else {
            continue;
         };
         let Ok(end) = usize::from_str_radix(end, 16) else {
            continue;
         };
         if cursor + page <= start {
            return cursor;
         }
         if end >= cursor {
            cursor = end.next_multiple_of(page);
         }
      }
      cursor
   }

   #[cfg(unix)]
   fn page_size() -> usize {
      // SAFETY: sysconf has no preconditions.
      usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096)
   }
}

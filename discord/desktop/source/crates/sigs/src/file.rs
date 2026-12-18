//! The Linux `x86_64` ELF viewed the way the dynamic linker maps it, for
//! offline tools.

use std::{borrow::Cow, num::TryFromIntError};

use object::{
   Endianness,
   elf::{self, FileHeader64},
   read::elf::{FileHeader, ProgramHeader, SectionHeader, SectionTable},
};
use phoenix_hook::image::{BuildId, Image, Segment};

#[derive(Debug, flub::Error)]
pub enum FileError {
   #[error("{path}: not an ELF file")]
   NotElf { path: String },
   #[error("{path}: {source}")]
   Parse {
      path: String,
      #[source]
      source: object::Error,
   },
   #[error("{path}: unsupported e_machine {machine}, only x86_64 is read")]
   Machine { path: String, machine: u16 },
   #[error("{path}: segment or section outside the file")]
   Truncated { path: String },
   #[error("{path}: relocation at {offset:#x} outside every segment")]
   Relocation { path: String, offset: usize },
   #[error("{path}: address does not fit in usize")]
   Address {
      path: String,
      #[source]
      source: TryFromIntError,
   },
   #[error("{path}: segment size {size} is too large")]
   TooLarge { path: String, size: u64 },
   #[error("{path}: unsupported ELF endianness")]
   Endian { path: String },
   #[error("{path}: malformed ELF segment")]
   Segment { path: String },
}

pub struct ElfFile<'a> {
   /// Segments at their link addresses with `R_X86_64_RELATIVE` relocations
   /// applied. RELR and REL keep the addend in place, which with a zero load
   /// base is already the final value.
   pub image: Image<'a>,
}

impl<'a> ElfFile<'a> {
   pub fn parse(path: &str, data: &'a [u8]) -> Result<Self, FileError> {
      if data.get(4) != Some(&2) {
         return Err(FileError::NotElf {
            path: path.to_owned(),
         });
      }
      Self::build(path, data)
   }

   /// The mapped image.
   #[must_use]
   pub const fn image(&self) -> &Image<'a> {
      &self.image
   }

   fn build(path: &str, data: &'a [u8]) -> Result<Self, FileError> {
      const MAX_TOTAL_LOAD: u64 = 1 << 30;
      let parse = |source| FileError::Parse {
         path: path.to_owned(),
         source,
      };
      let truncated = || FileError::Truncated {
         path: path.to_owned(),
      };
      let address = |source| FileError::Address {
         path: path.to_owned(),
         source,
      };

      let header = FileHeader64::<Endianness>::parse(data).map_err(parse)?;
      let endian = header.endian().map_err(parse)?;
      if endian != Endianness::Little {
         return Err(FileError::Endian {
            path: path.to_owned(),
         });
      }
      let pointer_width = match header.e_machine(endian) {
         elf::EM_X86_64 => 8,
         other => {
            return Err(FileError::Machine {
               path: path.to_owned(),
               machine: other.0,
            });
         },
      };
      let relative = elf::R_X86_64_RELATIVE.0;

      let mut image = Image {
         path: path.to_owned(),
         build_id: None,
         segments: Vec::new(),
         eh_frame_hdr: None,
         pointer_width,
      };
      let mut total_load: u64 = 0;
      for segment in header.program_headers(endian, data).map_err(parse)? {
         let bytes = segment.data(endian, data).map_err(|()| truncated())?;
         let vaddr_raw = segment.p_vaddr(endian);
         let vaddr = usize::try_from(vaddr_raw).map_err(address)?;
         let flags = segment.p_flags(endian);
         let memsz = segment.p_memsz(endian);
         let filesz = segment.p_filesz(endian);

         match segment.p_type(endian) {
            elf::PT_LOAD => {
               if memsz < filesz {
                  return Err(FileError::Segment {
                     path: path.to_owned(),
                  });
               }
               if vaddr_raw.checked_add(memsz).is_none() {
                  return Err(FileError::TooLarge {
                     path: path.to_owned(),
                     size: memsz,
                  });
               }
               total_load = total_load.checked_add(memsz).filter(|total| *total <= MAX_TOTAL_LOAD).ok_or_else(|| {
                  FileError::TooLarge {
                     path: path.to_owned(),
                     size: memsz,
                  }
               })?;
               image.segments.push(Segment {
                  addr: vaddr,
                  bytes: mapped(bytes, memsz)
                     .map_err(|size| FileError::TooLarge {
                        path: path.to_owned(),
                        size,
                     })?
                     .into(),
                  executable: flags.0 & elf::PF_X.0 != 0,
                  writable: flags.0 & elf::PF_W.0 != 0,
               });
            },
            elf::PT_NOTE if image.build_id.is_none() => image.build_id = BuildId::from_notes(bytes),
            elf::PT_GNU_EH_FRAME => image.eh_frame_hdr = Some(vaddr),
            _ => {},
         }
      }

      let sections = header.sections(endian, data).map_err(parse)?;
      apply_relocations(path, endian, data, &sections, relative, &mut image.segments)?;

      Ok(Self { image })
   }
}

/// The Linux `x86_64` Discord Phoenix ELF parsed from disk.
pub type BinaryFile<'a> = ElfFile<'a>;

/// A segment as loaded. Only segments with `.bss` or relocations get copied,
/// which keeps the large host library from doubling in memory.
fn mapped(bytes: &[u8], size: u64) -> Result<Cow<'_, [u8]>, u64> {
   // A malformed virtual size must not turn into an unbounded allocation.
   const MAX_SEGMENT: u64 = 1 << 30;
   if size > MAX_SEGMENT {
      return Err(size);
   }
   let length = usize::try_from(size).map_err(|_| size)?;
   if length == bytes.len() {
      return Ok(Cow::Borrowed(bytes));
   }
   let mut owned = bytes.to_vec();
   owned.resize(length, 0);
   Ok(Cow::Owned(owned))
}

fn plain_rela(bytes: &[u8], relative: u32) -> Vec<(usize, u64)> {
   bytes
      .as_chunks::<24>()
      .0
      .iter()
      .filter_map(|entry| {
         let word = |at: usize| u64::from_le_bytes(entry[at..at + 8].try_into().unwrap());
         let offset = usize::try_from(word(0)).ok()?;
         (word(8) & 0xFFFF_FFFF == u64::from(relative)).then_some((offset, word(16)))
      })
      .collect()
}

/// Writes the addends of `relative` relocations into the segments, as the
/// linker would at load.
fn apply_relocations<Elf>(
   path: &str,
   endian: Endianness,
   data: &[u8],
   sections: &SectionTable<'_, Elf>,
   relative: u32,
   segments: &mut [Segment<'_>],
) -> Result<(), FileError>
where
   Elf: FileHeader<Endian = Endianness>,
{
   for section in sections.iter() {
      let contents = || {
         section
            .data(endian, data)
            .map_err(|source| FileError::Parse {
               path: path.to_owned(),
               source,
            })
      };

      let relocs = match section.sh_type(endian) {
         elf::SHT_RELA => plain_rela(contents()?, relative),
         _ => continue,
      };

      for (offset, addend) in relocs {
         let segment = segments
            .iter_mut()
            .find(|segment| segment.contains(offset))
            .ok_or_else(|| FileError::Relocation {
               path: path.to_owned(),
               offset,
            })?;
         let Some(at) = offset.checked_sub(segment.addr) else {
            return Err(FileError::Relocation {
               path: path.to_owned(),
               offset,
            });
         };
         let Some(bytes) = segment.bytes.owned_mut() else {
            return Err(FileError::Relocation {
               path: path.to_owned(),
               offset,
            });
         };
         let Some(slot) = at.checked_add(8).and_then(|end| bytes.get_mut(at..end)) else {
            return Err(FileError::Relocation {
               path: path.to_owned(),
               offset,
            });
         };
         slot.copy_from_slice(&addend.to_le_bytes());
      }
   }
   Ok(())
}

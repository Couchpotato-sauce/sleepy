//! Live ELF inspection, byte-pattern scanning, and checked x86-64 patches.

pub mod image;
pub mod pattern;
#[cfg(target_arch = "x86_64")]
pub mod x86;

#[derive(Debug)]
pub enum Error {
   Attach {
      target: usize,
      message: &'static str,
   },
   Unmapped {
      addr: usize,
   },
   Restore {
      addr:  usize,
      state: &'static str,
      source: std::io::Error,
   },
   Protect {
      addr:   usize,
      source: std::io::Error,
   },
}

impl std::fmt::Display for Error {
   fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
      match self {
         Self::Attach { target, message } => {
            write!(formatter, "could not hook {target:#x}: {message}")
         },
         Self::Unmapped { addr } => write!(formatter, "{addr:#x} is not in any mapping"),
         Self::Restore { addr, state, .. } => {
            write!(formatter, "could not restore page {addr:#x} ({state})")
         },
         Self::Protect { addr, .. } => write!(formatter, "mprotect {addr:#x}"),
      }
   }
}

impl std::error::Error for Error {
   fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
      match self {
         Self::Restore { source, .. } | Self::Protect { source, .. } => Some(source),
         Self::Attach { .. } | Self::Unmapped { .. } => None,
      }
   }
}

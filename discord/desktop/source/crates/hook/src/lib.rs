//! Live ELF inspection, byte-pattern scanning, and checked x86-64 patches.

pub mod image;
pub mod pattern;
#[cfg(target_arch = "x86_64")]
pub mod x86;

#[derive(Debug, flub::Error)]
pub enum Error {
   #[error("could not hook {target:#x}: {message}")]
   Attach {
      target: usize,
      message: &'static str,
   },
   #[error("{addr:#x} is not in any mapping")]
   Unmapped { addr: usize },
   #[error("could not restore page {addr:#x} ({state})")]
   Restore {
      addr: usize,
      state: &'static str,
      #[source]
      source: std::io::Error,
   },
   #[error("mprotect {addr:#x}")]
   Protect {
      addr: usize,
      #[source]
      source: std::io::Error,
   },
}

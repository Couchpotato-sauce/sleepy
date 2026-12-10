//! Where Phoenix's gateway handlers live and how they are called.
//!
//! The event set is never compiled in.
//! [`GatewayRegistry`](registry::GatewayRegistry) walks the target's registry
//! at load time by event name, so a new Discord build brings its own events and
//! needs no table entry. `cargo run -p sigscan -- discord-phoenix` dumps what
//! it finds.
//!
//! This crate targets Linux `x86_64` Desktop Phoenix only.

#[cfg(not(feature = "phoenix-101368"))]
compile_error!(
   "phoenix-sigs is built for Phoenix 2.0.101368; enable `phoenix-101368`"
);

pub mod desktop;
#[cfg(feature = "file")]
pub mod file;
pub mod http;
pub mod registry;

/// The shipped Phoenix desktop build targets.
pub const TARGET: &str = "multi";

/// What a locator found, or why this build does not match it.
pub type Found<T> = Result<T, String>;

/// Hash of the locator sources, for caches keyed to them.
pub const SOURCE: &str = env!("PHOENIX_SIGS_SOURCE");

/// FNV-1a hash of `bytes`, for cache keys and function digests.
#[must_use]
pub fn fnv1a(bytes: &[u8]) -> u64 {
   bytes.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| {
      (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
   })
}

/// The only match, or how many there were.
fn one<T: Copy>(what: &str, found: &[T]) -> Found<T> {
   match found {
      [only] => Ok(*only),
      _ => Err(format!("{what} matched {} times", found.len())),
   }
}

/// `flag_override: Option<_>` in the store state, as the byte offsets of its
/// tag and value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct StaffField {
   pub tag:   usize,
   pub value: usize,
}

/// Offset of the handler pointer in a gateway registry entry `{name ptr, name
/// len, handler}`.
pub const GATEWAY_HANDLER_FIELD: usize = 2 * size_of::<usize>();

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawStr {
   pub ptr: *const u8,
   pub len: usize,
}

/// Host fields after `name` and `data` that a handler reads and a synthetic
/// event must carry.
const REST_WORDS: usize = 4;

/// Phoenix's gateway event, `name` and `data` are borrowed UTF-8 with `data`
/// holding the raw dispatch JSON. `rest` is opaque and copied through
/// unchanged.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GatewayEvent {
   pub name: RawStr,
   pub data: RawStr,
   pub rest: [std::mem::MaybeUninit<u64>; REST_WORDS],
}

/// The Rust `Result` a handler returns through a hidden pointer: 96 bytes
/// (12 words) on Linux Desktop Phoenix, with `Ok` niche `u64::MAX - 1`
/// (`0xffff_ffff_ffff_fffe`).
const RESULT_WORDS: usize = 12;
const OK_TAG: u64 = u64::MAX - 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HandlerResult(pub [u64; RESULT_WORDS]);

impl HandlerResult {
   pub const OK: Self = {
      let mut words = [0; RESULT_WORDS];
      words[0] = OK_TAG;
      Self(words)
   };

   #[cfg(test)]
   #[must_use]
   pub const fn is_ok(&self) -> bool {
      self.0[0] == OK_TAG
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn handler_result_abi_matches_target() {
      assert!(HandlerResult::OK.is_ok());
      let mut err = HandlerResult::OK;
      err.0[0] = 0;
      assert!(!err.is_ok());
      assert_eq!(size_of::<HandlerResult>(), 96);
      assert_eq!(HandlerResult::OK.0[0], 0xFFFF_FFFF_FFFF_FFFE);
   }
}

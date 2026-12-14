//! Reads and replaces the host's `SharedString` (`smol_str::SmolStr`) value.
//!
//! The representation is a 24-byte value: a tag byte, then either inline
//! characters (tags `0..=0x17`, length is the tag, bytes at `+1`), a static
//! `[ptr, len]` pair at `+8`/`+16` (tag `0x18`), or an `ArcInner<str>` pointer
//! at `+8` with the length at `+16` and the payload at `base+16` (tag `0x19`).

/// The string's bytes, or `None` when the value is empty, unreadable or an
/// unexpected variant.
///
/// # Safety
///
/// `value` must point at a live `SharedString` held by the caller for the
/// duration of the returned slice.
pub unsafe fn bytes<'a>(value: *const u8) -> Option<&'a [u8]> {
   let value_addr = value as usize;
   if value.is_null() || value_addr < 0x10000 || value_addr >> 47 != 0 {
      return None;
   }
   // SAFETY: the caller guarantees a live `SharedString`.
   let tag = unsafe { *value };
   let (data, len) = match tag {
      // SAFETY: inline characters sit at `+1` and the tag is the length.
      0..=0x17 => (unsafe { value.add(1) }, usize::from(tag)),
      0x18 => {
         // SAFETY: static strings hold `[ptr, len]` at `+8`/`+16`.
         let data = unsafe { value.add(8).cast::<*const u8>().read_unaligned() };
         // SAFETY: the static variant stores a live length at `+16`.
         let len = unsafe { value.add(16).cast::<usize>().read_unaligned() };
         (data, len)
      },
      0x19 => {
         // SAFETY: heap strings hold the `ArcInner<str>` base at `+8` and the
         // length at `+16`; the UTF-8 payload starts after the two counters.
         let base = unsafe { value.add(8).cast::<*const u8>().read_unaligned() };
         // SAFETY: the heap variant stores a live length at `+16`.
         let len = unsafe { value.add(16).cast::<usize>().read_unaligned() };
         if base.is_null()
            || (base as usize) < 0x10000
            || (base as usize) >> 47 != 0
            || (base as usize).checked_add(16).is_none()
         {
            return None;
         }
         // SAFETY: the checked heap base points at the `ArcInner<str>`.
         (unsafe { base.add(16) }, len)
      },
      _ => return None,
   };
   if data.is_null()
      || (data as usize) < 0x10000
      || (data as usize) >> 47 != 0
      || len == 0
      || len >= 128
      || (data as usize).checked_add(len).is_none()
   {
      return None;
   }
   // SAFETY: inline bytes live in the argument; static and heap payloads are
   // owned by the caller and live for the call.
   let bytes = unsafe { std::slice::from_raw_parts(data, len) };
   // Text is UTF-8 without control characters other than tab and newline.
   // Non-ASCII is valid: TextBlock titles carry emoji, and the font hook
   // needs to see them. A low pointer, invalid UTF-8 or a binary payload
   // means the argument is some other 24-byte value, not a SmolStr.
   (std::str::from_utf8(bytes).is_ok()
      && bytes
         .iter()
         .all(|&byte| byte == b'\t' || byte == b'\n' || !byte.is_ascii_control()))
   .then_some(bytes)
}

/// Replaces a live inline or static `SharedString` with the static variant.
///
/// Heap variants (`0x19`) are skipped: the loader cannot safely decrement the
/// host's `Arc`, and the matching Discord families are short inline values.
/// Skipping the heap form also avoids leaking its allocation.
///
/// # Safety
///
/// `value` points at a live, writable `SharedString` the caller owns for the
/// duration of the write, and `text` is `'static`.
pub unsafe fn replace_with_static(value: *mut u8, text: &'static str) {
   // SAFETY: the caller guarantees a live 24-byte value, whose first byte is
   // initialized for every variant.
   if !matches!(unsafe { value.read() }, 0..=0x18) {
      return;
   }
   // SAFETY: the caller guarantees 24 writable bytes. The static variant
   // needs no drop, and the family outlives the host's fonts.
   unsafe {
      value
         .add(8)
         .cast::<*const u8>()
         .write_unaligned(text.as_ptr());
      value.add(16).cast::<usize>().write_unaligned(text.len());
      value.write(0x18);
   }
}

#[cfg(test)]
mod tests {
   use super::{bytes, replace_with_static};

   #[test]
   fn reads_the_inline_variant() {
      // tag 4, "rain", then zero padding.
      let mut value = [0u8; 24];
      value[0] = 4;
      value[1..5].copy_from_slice(b"rain");
      // SAFETY: the test builds a live inline value.
      assert_eq!(unsafe { bytes(value.as_ptr()) }, Some(&b"rain"[..]));
   }

   #[test]
   fn reads_the_static_variant() {
      let text = b"boosts-row";
      let mut value = [0u8; 24];
      value[0] = 0x18;
      value[8..16].copy_from_slice(&(text.as_ptr() as usize).to_le_bytes());
      value[16..24].copy_from_slice(&text.len().to_le_bytes());
      // SAFETY: the test builds a live static value.
      assert_eq!(unsafe { bytes(value.as_ptr()) }, Some(&text[..]));
   }

   #[test]
   fn a_tuple_shaped_length_is_not_a_static_pointer() {
      // A 24-byte ElementId-style value: tag 0x18, then a length where a
      // static string would keep its pointer.
      let mut value = [0u8; 24];
      value[0] = 0x18;
      value[8..16].copy_from_slice(&10usize.to_le_bytes());
      // SAFETY: the test builds a live 24-byte value.
      assert!(unsafe { bytes(value.as_ptr()) }.is_none());
   }

   #[test]
   fn reads_utf8_text_but_rejects_binary() {
      // An inline emoji: tag 4, then the four UTF-8 bytes.
      let mut value = [0u8; 24];
      value[0] = 4;
      value[1..5].copy_from_slice("👍".as_bytes());
      // SAFETY: the test builds a live inline value.
      assert_eq!(unsafe { bytes(value.as_ptr()) }, Some("👍".as_bytes()));

      // Invalid UTF-8 and a control byte are not text.
      value[0] = 1;
      value[1] = 0xFF;
      // SAFETY: the test builds a live value with invalid UTF-8.
      assert!(unsafe { bytes(value.as_ptr()) }.is_none());
      value[1] = 0x07;
      // SAFETY: the test builds a live value with a control byte.
      assert!(unsafe { bytes(value.as_ptr()) }.is_none());
   }

   #[test]
   fn empty_and_unknown_variants_are_rejected() {
      let mut value = [0u8; 24];
      value[0] = 0x20;
      // SAFETY: the test builds a live value with an unknown tag.
      assert!(unsafe { bytes(value.as_ptr()) }.is_none());
      value[0] = 0;
      // SAFETY: a zero-length inline value.
      assert!(unsafe { bytes(value.as_ptr()) }.is_none());
      // SAFETY: a null pointer is rejected before any read.
      assert!(unsafe { bytes(std::ptr::null()) }.is_none());
   }

   #[test]
   fn replaces_inline_and_static_values_with_a_static_family() {
      for tag in [4, 0x18] {
         let mut value = [0u8; 24];
         value[0] = tag;
         value[1..5].copy_from_slice(b"rain");
         // SAFETY: the test builds a live 24-byte value.
         unsafe { replace_with_static(value.as_mut_ptr(), "Noto Sans") };
         // SAFETY: the static replacement is live in `value`.
         let replaced = unsafe { bytes(value.as_ptr()) };
         assert_eq!(replaced, Some(b"Noto Sans".as_slice()));
      }
   }

   #[test]
   fn leaves_heap_and_unknown_values_untouched() {
      for tag in [0x19, 0x20] {
         let mut value = [0u8; 24];
         value[0] = tag;
         value[1..5].copy_from_slice(b"rain");
         let before = value;
         // SAFETY: the test builds a live 24-byte value.
         unsafe { replace_with_static(value.as_mut_ptr(), "Noto Sans") };
         // A heap Arc belongs to the host; the loader must not overwrite it
         // without decrementing the Arc, so it stays byte-identical.
         assert_eq!(value, before, "tag {tag:#x} must stay untouched");
      }
   }

   #[test]
   fn reads_the_heap_variant() {
      let mut inner = [0u8; 20];
      inner[0..8].copy_from_slice(&1usize.to_le_bytes());
      inner[8..16].copy_from_slice(&1usize.to_le_bytes());
      inner[16..20].copy_from_slice(b"rain");
      let mut value = [0u8; 24];
      value[0] = 0x19;
      value[8..16].copy_from_slice(&(inner.as_ptr() as usize).to_le_bytes());
      value[16..24].copy_from_slice(&4usize.to_le_bytes());
      // SAFETY: the test builds a live heap-shaped value with a real payload.
      assert_eq!(unsafe { bytes(value.as_ptr()) }, Some(&b"rain"[..]));
   }
}

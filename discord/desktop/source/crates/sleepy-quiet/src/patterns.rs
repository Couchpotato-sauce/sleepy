//! Compile short literal lists into buckets. Each word costs its bytes and
//! one length byte. Looking up a bucket needs no allocation or delimiter scan.

const BUCKETS: usize = 32;

/// Only the low five bits of each byte affect the bucket, so ASCII case
/// variants land together. Collisions always get a full comparison.
const fn bucket(a: u8, b: u8) -> usize {
   ((a as usize * 5) ^ b as usize) & (BUCKETS - 1)
}

/// Borrow the variable-sized tail as a slice so all tables share the same
/// lookup code, regardless of the number or length of their words.
pub(crate) struct Patterns<T: ?Sized = [u8]> {
   offsets: [u16; BUCKETS + 1],
   words: T,
}

pub(crate) const fn packed_len(words: &[&str]) -> usize {
   let mut len = 0;
   let mut i = 0;
   while i < words.len() {
      len += 1 + words[i].len();
      i += 1;
   }
   len
}

pub(crate) const fn pack<const N: usize>(words: &[&str]) -> Patterns<[u8; N]> {
   assert!(N <= u16::MAX as usize);
   let mut table = Patterns {
      offsets: [0; BUCKETS + 1],
      words: [0; N],
   };
   let mut at = 0;
   let mut slot = 0;
   while slot < BUCKETS {
      let mut i = 0;
      while i < words.len() {
         let word = words[i].as_bytes();
         assert!(word.len() >= 2 && word.len() <= u8::MAX as usize);
         if bucket(word[0], word[1]) == slot {
            table.words[at] = word.len() as u8;
            let (_, dest) = table.words.split_at_mut(at + 1);
            dest.split_at_mut(word.len()).0.copy_from_slice(word);
            at += word.len() + 1;
         }
         i += 1;
      }
      slot += 1;
      table.offsets[slot] = at as u16;
   }
   assert!(at == N);
   table
}

macro_rules! patterns {
   ($($word:literal),+ $(,)?) => {{
      const WORDS: &[&str] = &[$($word),+];
      &$crate::patterns::pack::<{ $crate::patterns::packed_len(WORDS) }>(WORDS)
   }};
}
pub(crate) use patterns;

impl Patterns {
   fn candidates(&self, input: &[u8]) -> impl Iterator<Item = &[u8]> {
      let mut words = if let [a, b, ..] = input {
         let slot = bucket(*a, *b);
         &self.words[usize::from(self.offsets[slot])..usize::from(self.offsets[slot + 1])]
      } else {
         &[]
      };
      std::iter::from_fn(move || {
         let (&len, rest) = words.split_first()?;
         let (word, remaining) = rest.split_at(usize::from(len));
         words = remaining;
         Some(word)
      })
   }

   pub(crate) fn matches(&self, input: &[u8]) -> bool {
      self.candidates(input).any(|word| input == word)
   }

   pub(crate) fn matches_ignore_ascii_case(&self, input: &[u8]) -> bool {
      self
         .candidates(input)
         .any(|word| input.eq_ignore_ascii_case(word))
   }

   pub(crate) fn matches_prefix(&self, input: &[u8]) -> bool {
      self.candidates(input).any(|word| input.starts_with(word))
   }

   pub(crate) fn occurs_ignore_ascii_case(&self, input: &[u8]) -> bool {
      (0..input.len().saturating_sub(1)).any(|at| {
         let tail = &input[at..];
         self.candidates(tail).any(|word| {
            tail
               .get(..word.len())
               .is_some_and(|part| part.eq_ignore_ascii_case(word))
         })
      })
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn indexed_matches_agree_with_linear_search() {
      const WORDS: &[&str] = &["ab", "ABcd", "abb", "ac", "test", "TeSt", "a-b", "é"];
      const TABLE: &Patterns = &pack::<{ packed_len(WORDS) }>(WORDS);
      // Exercise every possible first pair, including collisions, non-ASCII
      // bytes, shorter prefixes and multiple words in the same bucket.
      for pair in 0..=u16::MAX {
         let [a, b] = pair.to_be_bytes();
         let input = [a, b, b'c', b'd'];
         for len in [2, 4] {
            let bytes = &input[..len];
            assert_eq!(
               TABLE.matches(bytes),
               WORDS.iter().any(|w| bytes == w.as_bytes())
            );
            assert_eq!(
               TABLE.matches_ignore_ascii_case(bytes),
               WORDS
                  .iter()
                  .any(|w| bytes.eq_ignore_ascii_case(w.as_bytes()))
            );
            assert_eq!(
               TABLE.matches_prefix(bytes),
               WORDS.iter().any(|w| bytes.starts_with(w.as_bytes()))
            );
            assert_eq!(
               TABLE.occurs_ignore_ascii_case(bytes),
               WORDS
                  .iter()
                  .any(|w| crate::contains_ignore_ascii_case(bytes, w.as_bytes()))
            );
         }
      }
   }

   #[test]
   fn short_inputs_and_truncated_words_are_misses() {
      const TABLE: &Patterns = patterns!("abc", "xyz");
      for input in [b"".as_slice(), b"x", b"ab", b"..xy"] {
         assert!(!TABLE.matches(input));
         assert!(!TABLE.matches_prefix(input));
         assert!(!TABLE.occurs_ignore_ascii_case(input));
      }
      assert!(TABLE.occurs_ignore_ascii_case(b"..XyZ"));
   }
}

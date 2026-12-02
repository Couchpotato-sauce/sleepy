//! Hashes the locator sources into `phoenix_sigs::SOURCE`, so a saved locator
//! result is never reused after the locators change.

use std::{
   fs,
   path::Path,
};

fn collect(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
   let Ok(entries) = fs::read_dir(dir) else {
      return;
   };
   for entry in entries.flatten() {
      let path = entry.path();
      if path.is_dir() {
         collect(&path, files);
      } else if path.extension().is_some_and(|extension| extension == "rs") {
         files.push(path);
      }
   }
}

fn main() {
   println!("cargo:rerun-if-changed=src");
   let mut files = Vec::new();
   collect(Path::new("src"), &mut files);
   files.sort();
   // The directory stamp covers added and removed files; the per-file lines
   // also cover edits to an existing nested module such as `desktop/`.
   for file in &files {
      println!("cargo:rerun-if-changed={}", file.display());
   }
   let mut hash = 0xCBF2_9CE4_8422_2325_u64;
   for file in files {
      for &byte in file.to_string_lossy().as_bytes() {
         hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
      }
      if let Ok(bytes) = fs::read(&file) {
         for &byte in &bytes {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
         }
      }
   }
   println!("cargo:rustc-env=PHOENIX_SIGS_SOURCE={hash:016x}");
}

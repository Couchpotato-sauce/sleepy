//! Embeds the current desktop target and hashes the locator sources into
//! `phoenix_sigs::SOURCE`, so a saved locator result is never reused after the
//! locators or target change.

use std::{env, fmt::Write as _, fs, path::Path};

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

/// Reads a plain `KEY=value` target file, with optional surrounding quotes.
fn target_value<'a>(text: &'a str, key: &str) -> &'a str {
   let prefix = format!("{key}=");
   let value = text
      .lines()
      .find_map(|line| line.strip_prefix(prefix.as_str()))
      .map_or_else(|| panic!("target.conf is missing {key}"), str::trim);
   value
      .strip_prefix('"')
      .and_then(|inner| inner.strip_suffix('"'))
      .unwrap_or(value)
}

fn main() {
   let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
   let target_path = Path::new(&manifest_dir).join("../../../target.conf");
   println!("cargo:rerun-if-changed={}", target_path.display());
   println!("cargo:rerun-if-changed=src");
   let mut files = Vec::new();
   collect(Path::new("src"), &mut files);
   files.sort();
   // The directory stamp covers added and removed files; the per-file lines
   // also cover edits to an existing nested module such as `desktop/`.
   for file in &files {
      println!("cargo:rerun-if-changed={}", file.display());
   }
   let target_text = fs::read_to_string(&target_path).expect("cannot read target.conf");
   let build_hex = target_value(&target_text, "BUILD_ID");
   let build_id = (0..build_hex.len())
      .step_by(2)
      .map(|at| u8::from_str_radix(&build_hex[at..at + 2], 16).expect("BUILD_ID must be hex"))
      .collect::<Vec<_>>();
   assert_eq!(build_id.len(), 20, "BUILD_ID must be a 20-byte value");
   let mut hash = 0xCBF2_9CE4_8422_2325_u64;
   for file in &files {
      for &byte in file.to_string_lossy().as_bytes() {
         hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
      }
      if let Ok(bytes) = fs::read(file) {
         for &byte in &bytes {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
         }
      }
   }
   for &byte in target_text.as_bytes() {
      hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
   }
   println!("cargo:rustc-env=PHOENIX_SIGS_SOURCE={hash:016x}");
   let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
   let mut generated = String::from("// Generated from target.conf.\n");
   writeln!(
      generated,
      "pub const TARGET_NAME: &str = {:?};",
      target_value(&target_text, "TARGET")
   )
   .expect("write target name");
   writeln!(
      generated,
      "pub const TARGET_VERSION: &str = {:?};",
      target_value(&target_text, "VERSION")
   )
   .expect("write target version");
   generated.push_str("pub const TARGET_BUILD_ID: [u8; 20] = [");
   for (i, byte) in build_id.iter().enumerate() {
      if i > 0 {
         generated.push_str(", ");
      }
      write!(generated, "0x{byte:02x}").expect("write build ID byte");
   }
   generated.push_str("];\n");
   fs::write(Path::new(&out_dir).join("target.rs"), generated).expect("write target.rs");
}

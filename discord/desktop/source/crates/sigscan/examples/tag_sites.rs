use phoenix_sigs::{desktop, file::BinaryFile};
fn main() {
   let path = std::env::args().nth(1).expect("binary path");
   let data = std::fs::read(&path).expect("read");
   let parsed = BinaryFile::parse(&path, &data).expect("parse");
   let image = parsed.image();
   let base = image.segments.iter().map(|s| s.addr).min().expect("base");
   for skip in desktop::server_tag_badges(image).expect("locate") {
      println!(
         "{} rva={:#x} live={:#x} patch={:02x?}",
         skip.surface,
         skip.at,
         base + skip.at,
         skip.patch
      );
   }
}

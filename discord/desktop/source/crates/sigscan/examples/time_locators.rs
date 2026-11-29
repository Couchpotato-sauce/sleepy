//! Times the locators the native loader runs at prepare time.

use std::time::Instant;

use phoenix_sigs::{
   desktop,
   file::BinaryFile,
   http::DesktopHttpTransport,
   registry::GatewayRegistry,
};

fn time<T>(name: &str, f: impl FnOnce() -> T) -> T {
   let started = Instant::now();
   let value = f();
   println!("{name}: {:?}", started.elapsed());
   value
}

fn main() {
   let path = std::env::args().nth(1).expect("path");
   let data = std::fs::read(&path).expect("read");
   let parsed = BinaryFile::parse(&path, &data).expect("parse");
   let image = parsed.image();

   let gpui = time("gpui first", || desktop::gpui(image));
   let gpui = gpui.expect("gpui");
   for i in 1..5 {
      let again = time(&format!("gpui again {i}"), || desktop::gpui(image));
      println!("  ok={}", again.is_ok());
   }
   for i in 0..3 {
      let style = time(&format!("gpui_style {i}"), || {
         desktop::gpui_style(image, &gpui)
      });
      println!("  ok={}", style.is_ok());
   }
   let layout = time("settings layout", || {
      desktop::gpui_settings_layout(image, &gpui)
   });
   println!("  ok={}", layout.is_ok());

   let pending = time("pending counts", || desktop::pending_counts(image));
   if let Ok(pending) = pending {
      let home = time("home count", || {
         desktop::home_count(image, pending.friend_requests)
      });
      println!("  ok={}", home.is_ok());
      let badge = time("home badge", || {
         desktop::home_badge(image, pending.friend_requests)
      });
      println!("  ok={}", badge.is_ok());
   }
   let relationships = time("relationship counts", || {
      desktop::relationship_counts(image)
   });
   println!("  ok={}", relationships.is_ok());
   let staff = time("staff", || desktop::staff(image));
   println!("  ok={}", staff.is_ok());
   let access = time("access gate", || desktop::access_gate(image));
   println!("  ok={}", access.is_ok());
   let stream = time("stream", || desktop::stream_quality(image));
   println!("  ok={}", stream.is_ok());
   let gift = time("composer gift", || desktop::composer_gift(image));
   println!("  ok={}", gift.is_ok());
   let label = time("settings label", || desktop::settings_label_parts(image));
   println!("  ok={}", label.is_ok());
   let visibility = time("settings visibility", || {
      desktop::settings_visibility(image)
   });
   println!("  ok={}", visibility.is_ok());
   let section = time("settings section", || desktop::settings_section(image));
   println!("  ok={}", section.is_ok());
   let http = time("http", || DesktopHttpTransport::locate(image));
   println!("  ok={}", http.is_ok());
   let gateway = time("gateway", || GatewayRegistry::locate(image));
   println!("  ok={}", gateway.is_ok());

   let prologue: &[u8] = &[
      0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xF3, 0x49, 0x89, 0xFE,
      0xC6, 0x44, 0x24, 0x08, 0x02,
   ];
   let hits = time("divhide prologue scan", || image.find_bytes(prologue));
   println!("  hits={}", hits.len());
   for (index, source) in [
      "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE 0F 10 02 48 8B 42 10",
      "41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE 0F 10 02 8B 42 10",
   ]
   .iter()
   .enumerate()
   {
      let pattern = phoenix_hook::pattern::Pattern::new(source);
      let hits = time(&format!("composer scan {index}"), || image.scan(pattern));
      println!("  hits={}", hits.len());
   }
   let text_prologue = phoenix_hook::pattern::Pattern::new(
      "55 41 57 41 56 53 48 81 EC 38 07 00 00 49 89 D6 48 89 F3 49 89 FF",
   );
   let hits = time("textblock prologue scan", || image.scan(text_prologue));
   println!("  hits={}", hits.len());
   let boosts_prefix: &[u8] = &[
      0x53, 0x48, 0x81, 0xEC, 0xB0, 0x00, 0x00, 0x00, 0x48, 0x89, 0xFB, 0x80, 0x3A, 0x00, 0x74,
      0x36, 0x48, 0x8D, 0x7C, 0x24, 0x28, 0xB9, 0x88, 0x00, 0x00, 0x00, 0xF3, 0xA4, 0x48, 0x8D,
      0x35,
   ];
   let hits = time("boosts prefix scan", || image.find_bytes(boosts_prefix));
   println!("  hits={}", hits.len());
   let hits = time("boosts literal scan", || image.find_bytes(b"boosts-row"));
   println!("  hits={}", hits.len());
   let hits = time("ui webkit scan", || {
      image.find_bytes(b"::-webkit-scrollbar-track{visibility:hidden}")
   });
   println!("  hits={}", hits.len());
   let hits = time("ui fallback scan", || {
      image.find_bytes(b"scrollbar-color:transparent transparent")
   });
   println!("  hits={}", hits.len());
   let va = time("va scaler", || desktop::va_scaler_lookup(image));
   println!("  ok={}", va.is_ok());
}

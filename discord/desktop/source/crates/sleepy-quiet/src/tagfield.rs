//! Removes server and clan tags from the client's own decoders.
//!
//! The REST client streams large user lists as compressed bodies, so the HTTP
//! body filter never sees them and the gateway filter never runs. The typed
//! decoders and the JSON helpers look each field up by its own name; renaming
//! the shared field-name literal to a key Discord never sends makes every
//! decoder treat the tag as absent. The replacement has the same length, so
//! the field tables and their offsets stay valid.
//!
//! The rename is applied once at startup and gated by `declutter.serverTags`.
//! Turning the setting on again takes effect on the next start.

use crate::{config, locs};
use phoenix_hook::image::Image;

pub fn install(image: &Image<'static>) {
   if !config::get().declutter.hide_server_tags() {
      return;
   }
   let fields = match locs::tag_fields(image) {
      Ok(fields) => fields,
      Err(err) => {
         log::warn!("server tags: {err}; streamed bodies stay unfiltered");
         return;
      },
   };
   let mut renamed = 0;
   for field in fields {
      if field.original.len() != field.replacement.len()
         || image.read(field.at, field.original.len()) != Some(&field.original[..])
      {
         continue;
      }
      // SAFETY: the locator proved the bytes are a decoder field name in a
      // live load segment, this runs from the constructor before Discord's
      // threads, and the replacement keeps the field's length and alignment.
      match unsafe { image.write_code(field.at, &field.replacement) } {
         Ok(()) => renamed += 1,
         Err(err) => log::warn!("server tags: cannot rename a field: {err}"),
      }
   }
   log::info!("server tags: renamed {renamed} decoder field names");
}

#[cfg(test)]
mod tests {
   #[test]
   fn replacements_keep_the_field_length() {
      for (original, replacement) in phoenix_sigs::desktop::TAG_FIELDS {
         assert_eq!(original.len(), replacement.len());
         assert_ne!(original, replacement);
      }
   }
}

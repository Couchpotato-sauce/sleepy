use std::collections::HashMap;

use phoenix_hook::image::Image;

use crate::GATEWAY_HANDLER_FIELD;

/// Every Phoenix build has this event, so its entry seeds the walk.
const SEED: &str = "MESSAGE_CREATE";
/// Seeds the walk over the session/domain reducers (`READY_SUPPLEMENTAL`,
/// `RESUMED`, etc.) whose slice sits separately from the main registry or
/// domain table.
const DOMAIN_SEED: &str = "READY_SUPPLEMENTAL";
const MAX_NAME: usize = 64;

#[derive(Debug)]
pub enum Error {
   NotFound {
      seed: &'static str,
   },
   Ambiguous {
      seed:  &'static str,
      slots: Vec<usize>,
   },
}

impl std::fmt::Display for Error {
   fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
      match self {
         Self::NotFound { seed } => write!(formatter, "no gateway table holds {seed}"),
         Self::Ambiguous { seed, slots } => {
            write!(formatter, "{} gateway tables hold {seed}", slots.len())
         },
      }
   }
}

impl std::error::Error for Error {}

/// A gateway event that exists in the loaded target. Only
/// [`GatewayRegistry`] makes these, so holding one proves the event is live.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct EventId(usize);

impl EventId {
   /// Position in [`GatewayRegistry::iter`] order.
   #[must_use]
   pub const fn index(self) -> usize {
      self.0
   }
}

#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct GatewayEntry {
   pub name:    String,
   /// All registry table slots holding this event's `{name_ptr, name_len,
   /// handler}` record. Android has one slot per event; desktop builds can
   /// emit duplicate copies of the static domain table across codegen units.
   pub slots:   Vec<usize>,
   pub handler: usize,
}

/// The target's gateway registry, walked from [`SEED`].
///
/// The walk crosses either a flat `{name_ptr, name_len, handler}` table
/// (Android) or `libdiscord`'s 40-byte per-domain descriptor table (Desktop),
/// plus any separate [`DOMAIN_SEED`] slice (`READY_SUPPLEMENTAL`, etc.).
#[derive(serde::Serialize, serde::Deserialize)]
pub struct GatewayRegistry {
   entries: Vec<GatewayEntry>,
   by_name: HashMap<String, EventId>,
}

impl GatewayRegistry {
   pub fn locate(image: &Image<'_>) -> Result<Self, Error> {
      let mut entries = locate_primary(image)?;
      match walk_flat(image, DOMAIN_SEED) {
         Ok(domain) => merge_entries(&mut entries, domain),
         Err(Error::NotFound { .. }) => {},
         Err(err) => return Err(err),
      }

      let by_name = entries
         .iter()
         .enumerate()
         .map(|(index, entry)| (entry.name.clone(), EventId(index)))
         .collect();

      Ok(Self { entries, by_name })
   }

   #[must_use]
   pub fn id(&self, name: &str) -> Option<EventId> {
      self.by_name.get(name).copied()
   }

   /// # Panics
   ///
   /// When `id` came from another registry, which one process never has.
   #[must_use]
   pub fn entry(&self, id: EventId) -> &GatewayEntry {
      &self.entries[id.0]
   }

   pub fn iter(&self) -> impl Iterator<Item = (EventId, &GatewayEntry)> {
      self
         .entries
         .iter()
         .enumerate()
         .map(|(index, entry)| (EventId(index), entry))
   }

   /// Checks that a deserialized registry still describes `image`: every
   /// handler starts a function, every slot holds its handler, and every name
   /// resolves to its entry. A saved registry skips the walk, so it needs
   /// this before its handlers become function pointers.
   pub fn validate(&self, image: &Image<'_>) -> Result<(), String> {
      if self.entries.is_empty() {
         return Err("the gateway registry is empty".to_owned());
      }
      for entry in &self.entries {
         if entry.name.is_empty()
            || entry.name.len() > MAX_NAME
            || !entry
               .name
               .bytes()
               .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
         {
            return Err(format!("{:?}: the event name is not an event id", entry.name));
         }
         if entry.slots.is_empty() {
            return Err(format!("{}: the event has no registry slot", entry.name));
         }
         if !image.is_function(entry.handler) {
            return Err(format!("{}: the handler is not a function", entry.name));
         }
         for &slot in &entry.slots {
            if slot % image.pointer_width != 0 {
               return Err(format!("{}: a registry slot is unaligned", entry.name));
            }
            let name = image.read_usize(slot).and_then(|name| {
               let width = image.pointer_width;
               let len = image.read_usize(slot.checked_add(width)?)?;
               (len == entry.name.len()).then_some(())?;
               image.read(name, len)
            });
            if image.is_code(slot) || name != Some(entry.name.as_bytes()) {
               return Err(format!("{}: the registry slot holds another record", entry.name));
            }
            match slot.checked_add(2 * image.pointer_width).and_then(|addr| image.read_usize(addr)) {
               Some(found) if found == entry.handler => {},
               Some(found) => {
                  return Err(format!(
                     "{}: the registry slot holds {found:#x}, not {:#x}",
                     entry.name, entry.handler
                  ));
               },
               None => return Err(format!("{}: a registry slot is not mapped", entry.name)),
            }
         }
      }
      if self.by_name.len() != self.entries.len() {
         return Err("the saved name index does not cover every event".to_owned());
      }
      for (name, id) in &self.by_name {
         match self.entries.get(id.0) {
            Some(entry) if entry.name == *name => {},
            _ => return Err(format!("{name}: the saved name index is out of range")),
         }
      }
      for (index, entry) in self.entries.iter().enumerate() {
         if self.by_name.get(&entry.name) != Some(&EventId(index)) {
            return Err(format!("{}: the saved name index is incomplete", entry.name));
         }
      }
      Ok(())
   }
}

/// Finds the primary event table(s) containing [`SEED`]. Supports both a
/// single flat table (Android) and one or more per-domain descriptor tables
/// (Desktop `libdiscord`).
fn locate_primary(image: &Image<'_>) -> Result<Vec<GatewayEntry>, Error> {
   let mut seeds = table_entries(image, SEED, GATEWAY_HANDLER_FIELD);
   seeds.sort_unstable();
   seeds.dedup();
   if seeds.is_empty() {
      return Err(Error::NotFound { seed: SEED });
   }

   // Try walking domain descriptor tables anchored at each seed slice first.
   let mut domain_entries = Vec::new();
   let mut all_domains = true;
   for &(slot, _) in &seeds {
      let slice_start = walk_slice_start(image, slot);
      let Some(found) = walk_domains_from_slice(image, slice_start) else {
         all_domains = false;
         break;
      };
      merge_entries(&mut domain_entries, found);
   }
   if all_domains && !domain_entries.is_empty() {
      return Ok(domain_entries);
   }

   match seeds.as_slice() {
      [(slot, _)] => Ok(walk_from_slot(image, *slot)),
      _ => {
         Err(Error::Ambiguous {
            seed:  SEED,
            slots: seeds.iter().map(|(slot, _)| *slot).collect(),
         })
      },
   }
}

fn merge_entries(target: &mut Vec<GatewayEntry>, incoming: Vec<GatewayEntry>) {
   for entry in incoming {
      if let Some(existing) = target.iter_mut().find(|known| known.name == entry.name) {
         if existing.handler == entry.handler {
            for slot in entry.slots {
               if !existing.slots.contains(&slot) {
                  existing.slots.push(slot);
               }
            }
         }
      } else {
         target.push(entry);
      }
   }
}

fn entry(image: &Image<'_>, slot: usize) -> Option<GatewayEntry> {
   let ptr_size = image.pointer_width;
   let name = image.read_usize(slot)?;
   let len = image.read_usize(slot + ptr_size)?;
   let handler = image.read_usize(slot + 2 * ptr_size)?;
   if !(1..=MAX_NAME).contains(&len) || !image.is_function(handler) {
      return None;
   }
   let name = image.read(name, len)?;
   if !name
      .iter()
      .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_')
   {
      return None;
   }
   Some(GatewayEntry {
      name:    String::from_utf8(name.to_vec()).ok()?,
      slots:   vec![slot],
      handler,
   })
}

fn walk_slice_start(image: &Image<'_>, start: usize) -> usize {
   let stride = 3 * image.pointer_width;
   let mut first = start;
   while let Some(previous) = first.checked_sub(stride)
      && entry(image, previous).is_some()
   {
      first = previous;
   }
   first
}

fn walk_from_slot(image: &Image<'_>, start: usize) -> Vec<GatewayEntry> {
   let stride = 3 * image.pointer_width;
   let first = walk_slice_start(image, start);
   (0..)
      .map(|index| first + index * stride)
      .map_while(|slot| entry(image, slot))
      .collect()
}

fn walk_flat(image: &Image<'_>, seed: &'static str) -> Result<Vec<GatewayEntry>, Error> {
   let mut seeds = table_entries(image, seed, 2 * image.pointer_width);
   seeds.sort_unstable();
   seeds.dedup();
   if seeds.is_empty() {
      return Err(Error::NotFound { seed });
   }
   // Desktop builds can emit duplicate copies of the static domain table
   // across codegen units. Walk the largest table first and merge identical
   // entries; a name that resolves to two handlers in equally sized tables is
   // still ambiguous. Smaller stray tables are registrations from another
   // component, not the domain slice the dispatcher walks.
   let mut tables: Vec<(usize, Vec<GatewayEntry>)> = seeds
      .iter()
      .map(|&(slot, _)| (slot, walk_from_slot(image, slot)))
      .collect();
   tables.sort_unstable_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
   let mut out: Vec<GatewayEntry> = Vec::new();
   let mut source_size: HashMap<String, usize> = HashMap::new();
   for (_, entries) in tables {
      let size = entries.len();
      for entry in entries {
         if let Some(existing) = out.iter_mut().find(|known| known.name == entry.name) {
            if existing.handler != entry.handler {
               if source_size.get(&entry.name).is_none_or(|&origin| origin <= size) {
                  return Err(Error::Ambiguous {
                     seed,
                     slots: seeds.iter().map(|(slot, _)| *slot).collect(),
                  });
               }
               continue;
            }
            for slot in entry.slots {
               if !existing.slots.contains(&slot) {
                  existing.slots.push(slot);
               }
            }
         } else {
            source_size.insert(entry.name.clone(), size);
            out.push(entry);
         }
      }
   }
   Ok(out)
}

/// Checks whether `slice_start` is referenced by a 5-word `libdiscord` domain
/// descriptor `{name_ptr, name_len, domain_id, slice_ptr, slice_len}` and, if
/// so, walks the entire contiguous domain table.
fn walk_domains_from_slice(image: &Image<'_>, slice_start: usize) -> Option<Vec<GatewayEntry>> {
   let ptr_size = image.pointer_width;
   let domain_stride = 5 * ptr_size;
   let slice_field = 3 * ptr_size;

   let anchor = image
      .pointers_to(slice_start)
      .into_iter()
      .filter_map(|ptr_slot| ptr_slot.checked_sub(slice_field))
      .find(|&desc| domain_entries(image, desc).is_some())?;

   let mut first = anchor;
   while let Some(prev) = first.checked_sub(domain_stride)
      && domain_entries(image, prev).is_some()
   {
      first = prev;
   }

   let mut out = Vec::new();
   let mut domains = 0usize;
   let mut cur = first;
   while let Some(slice_entries) = domain_entries(image, cur) {
      domains += 1;
      merge_entries(&mut out, slice_entries);
      cur += domain_stride;
   }
   (domains >= 2 && !out.is_empty()).then_some(out)
}

/// Parses one `libdiscord` domain descriptor at `addr`:
/// `{name_ptr, name_len, domain_id, slice_ptr, slice_len}`.
fn domain_entries(image: &Image<'_>, addr: usize) -> Option<Vec<GatewayEntry>> {
   let ptr_size = image.pointer_width;
   let name_ptr = image.read_usize(addr)?;
   let name_len = image.read_usize(addr + ptr_size)?;
   let domain_id = image.read_usize(addr + 2 * ptr_size)?;
   let slice_ptr = image.read_usize(addr + 3 * ptr_size)?;
   let slice_len = image.read_usize(addr + 4 * ptr_size)?;

   if !(1..=MAX_NAME).contains(&name_len) || domain_id > 1024 || slice_len > 256 {
      return None;
   }
   let name = image.read(name_ptr, name_len)?;
   if !name
      .iter()
      .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_')
   {
      return None;
   }
   let stride = 3 * ptr_size;
   let mut out = Vec::with_capacity(slice_len);
   for index in 0..slice_len {
      out.push(entry(image, slice_ptr + index * stride)?);
   }
   Some(out)
}

/// `(slot, code)` for every `{name ptr, name len, ...}` entry named `key` whose
/// pointer `field` bytes in starts a function.
fn table_entries(image: &Image<'_>, key: &str, field: usize) -> Vec<(usize, usize)> {
   let ptr_size = image.pointer_width;
   let field = if field == GATEWAY_HANDLER_FIELD {
      2 * ptr_size
   } else {
      field
   };
   let mut out = Vec::new();
   for string in image.find_bytes_iter(key.as_bytes()) {
      for slot in image.pointers_to(string) {
         if image.read_usize(slot + ptr_size) != Some(key.len()) {
            continue;
         }
         let Some(code) = image.read_usize(slot + field) else {
            continue;
         };
         if image.is_function(code) {
            out.push((slot, code));
         }
      }
      if !out.is_empty() {
         break;
      }
   }
   out
}

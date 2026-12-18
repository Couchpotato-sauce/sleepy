//! Link rewriting: tracking parameters (`ClearURLs`) and embed-friendly mirrors.

use std::borrow::Cow;

use crate::config::{FixEmbeds, clean_domain};

/// A URL found in a message, and the byte range it occupies.
struct Link {
   start: usize,
   end: usize,
}

fn find_links(text: &str) -> impl Iterator<Item = Link> + '_ {
   let bytes = text.as_bytes();
   let mut at = 0;
   std::iter::from_fn(move || {
      loop {
         // Both schemes start with h; skip the bytes that cannot start one.
         at += memchr::memchr2(b'h', b'H', &bytes[at..])?;
         let rest = &bytes[at..];
         let scheme = if rest.len() >= 8 && rest[..8].eq_ignore_ascii_case(b"https://") {
            8
         } else if rest.len() >= 7 && rest[..7].eq_ignore_ascii_case(b"http://") {
            7
         } else {
            at += 1;
            continue;
         };
         let start = at;
         let mut end = at + scheme;
         let mut depth = 0u32;
         while end < bytes.len() {
            let byte = bytes[end];
            match byte {
               b' ' | b'\t' | b'\n' | b'\r' | b'<' | b'>' | b'`' | b'|' | b'"' | b'\'' => break,
               b'(' => depth += 1,
               b')' => {
                  if depth == 0 {
                     break;
                  }
                  depth -= 1;
               },
               _ => {},
            }
            end += 1;
         }
         at = end;
         if end > start + scheme {
            return Some(Link { start, end });
         }
      }
   })
}

fn split_suffix(url: &str) -> (&str, &str) {
   let trimmed = url.trim_end_matches(['.', ',', '!', '?', ';', ':', ']']);
   let trimmed = trimmed
      .strip_suffix("**")
      .or_else(|| trimmed.strip_suffix("~~"))
      .unwrap_or(trimmed);
   (&url[..trimmed.len()], &url[trimmed.len()..])
}

fn host_of(url: &str) -> Option<&str> {
   let after = url.split_once("//")?.1;
   let authority = after.split(['/', '?', '#']).next()?;
   let host = authority
      .rsplit_once('@')
      .map_or(authority, |(_, host)| host)
      .split(':')
      .next()?;
   Some(host.trim_end_matches('.'))
}

fn percent_decode(value: &str) -> String {
   let bytes = value.as_bytes();
   let mut out = Vec::with_capacity(bytes.len());
   let mut at = 0;
   while at < bytes.len() {
      if bytes[at] == b'%'
         && at + 2 < bytes.len()
         && bytes[at + 1].is_ascii_hexdigit()
         && bytes[at + 2].is_ascii_hexdigit()
      {
         let hex = &value[at + 1..at + 3];
         if let Ok(byte) = u8::from_str_radix(hex, 16) {
            out.push(byte);
            at += 3;
            continue;
         }
      }
      out.push(bytes[at]);
      at += 1;
   }
   String::from_utf8_lossy(&out).into_owned()
}

fn lowercase(text: &str) -> Cow<'_, str> {
   if text.bytes().any(|byte| byte.is_ascii_uppercase()) {
      Cow::Owned(text.to_ascii_lowercase())
   } else {
      Cow::Borrowed(text)
   }
}

fn scoped_tracker(key: &str, host: &str) -> bool {
   let social = host == "twitter.com"
      || host.ends_with(".twitter.com")
      || host == "x.com"
      || host.ends_with(".x.com")
      || host == "tiktok.com"
      || host.ends_with(".tiktok.com");
   let youtube = host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be";
   let media = youtube
      || host == "spotify.com"
      || host.ends_with(".spotify.com")
      || host == "soundcloud.com"
      || host.ends_with(".soundcloud.com");
   match key {
      "s" | "t" => social,
      "feature" | "pp" => youtube,
      "si" => media,
      _ => false,
   }
}

/// Tracker keys that do not depend on the host.
fn is_tracker_key(key: &str) -> bool {
   key.starts_with("utm_")
      || matches!(
         key,
         "ref_src"
            | "ref_url"
            | "fbclid"
            | "gclid"
            | "dclid"
            | "gbraid"
            | "wbraid"
            | "msclkid"
            | "yclid"
            | "twclid"
            | "ttclid"
            | "igshid"
            | "igsh"
            | "mc_eid"
            | "mc_cid"
      )
      || key.starts_with("_hsenc")
      || key.starts_with("_hsmi")
      || key.starts_with("mkt_tok")
      || key.starts_with("oly_anon_id")
      || key.starts_with("oly_enc_id")
      || key.starts_with("vero_id")
      || key.starts_with("wickedid")
      || key.starts_with("__s")
}

fn clean_one(url: &str) -> Option<String> {
   let query_at = url.find('?')?;
   let hash = url.find('#');
   if matches!(hash, Some(hash) if hash < query_at) {
      return None;
   }
   let end = hash.unwrap_or(url.len());
   let host = host_of(url)?;
   let mut lower_host = None;
   let mut out = None;
   // Copy the unchanged prefix only at the first removal. Keep the original
   // spelling of every retained pair, including its percent escapes.
   let mut separator = query_at;
   for pair in url[query_at + 1..end].split('&') {
      let key = pair.split_once('=').map_or(pair, |(key, _)| key);
      let decoded;
      let key = if key.as_bytes().contains(&b'%') {
         decoded = percent_decode(key);
         decoded.as_str()
      } else {
         key
      };
      let key = lowercase(key);
      let scoped = matches!(key.as_ref(), "s" | "t" | "feature" | "pp" | "si");
      if pair.is_empty()
         || is_tracker_key(&key)
         || (scoped && scoped_tracker(&key, lower_host.get_or_insert_with(|| lowercase(host))))
      {
         if out.is_none() {
            let mut prefix = String::with_capacity(url.len());
            prefix.push_str(&url[..separator]);
            out = Some(prefix);
         }
      } else if let Some(out) = &mut out {
         out.push(if out.len() == query_at { '?' } else { '&' });
         out.push_str(pair);
      }
      separator += 1 + pair.len();
   }
   let mut out = out?;
   out.push_str(&url[end..]);
   Some(out)
}

/// Removes tracking parameters from every link in `text`, or `None` when
/// there is no link to inspect or no parameter to remove, so an unchanged
/// message is not copied or rewritten.
pub fn clean_links(text: &str) -> Option<String> {
   if !text.as_bytes().contains(&b'?') {
      return None;
   }
   let mut out = String::new();
   let mut last = 0;
   for link in find_links(text) {
      let (url, suffix) = split_suffix(&text[link.start..link.end]);
      if let Some(clean) = clean_one(url) {
         if last == 0 {
            out.reserve(text.len());
         }
         out.push_str(&text[last..link.start]);
         out.push_str(&clean);
         out.push_str(suffix);
         last = link.end;
      }
   }
   if last == 0 {
      return None;
   }
   out.push_str(&text[last..]);
   Some(out)
}

fn rewrite_host(host: &str, config: &FixEmbeds, rules: &[(String, String)]) -> Option<String> {
   let lower = lowercase(host);
   let bare = lower
      .strip_prefix("www.")
      .or_else(|| lower.strip_prefix("m."))
      .or_else(|| lower.strip_prefix("mobile."))
      .unwrap_or(&lower);
   if config.twitter && matches!(bare, "twitter.com" | "x.com") {
      let domain = clean_domain(&config.twitter_domain);
      return (!domain.is_empty()).then_some(domain);
   }
   if config.instagram && bare == "instagram.com" {
      let domain = clean_domain(&config.instagram_domain);
      return (!domain.is_empty()).then_some(domain);
   }
   if config.tiktok && matches!(bare, "tiktok.com" | "vm.tiktok.com" | "vt.tiktok.com") {
      let domain = clean_domain(&config.tiktok_domain);
      if domain.is_empty() {
         return None;
      }
      let sub = if lower.starts_with("vm.") {
         "vm."
      } else if lower.starts_with("vt.") {
         "vt."
      } else {
         ""
      };
      return Some(format!("{sub}{domain}"));
   }
   for (from, to) in rules {
      if lower.as_ref() == from || bare == from {
         return Some(to.clone());
      }
   }
   None
}

/// Rewrites X, Instagram, `TikTok` and custom domains to embed-friendly
/// mirrors, or `None` when there is no link to rewrite.
pub fn fix_embeds(text: &str, config: &FixEmbeds) -> Option<String> {
   if !config.enabled {
      return None;
   }
   let mut out = String::new();
   let mut last = 0;
   for link in find_links(text) {
      let raw = &text[link.start..link.end];
      let authority_at = raw.find("//")?;
      let after = &raw[authority_at + 2..];
      let authority_end = after.find(['/', '?', '#']).unwrap_or(after.len());
      let authority = &after[..authority_end];
      let (userinfo, host) = authority
         .rsplit_once('@')
         .map_or(("", authority), |(userinfo, host)| (userinfo, host));
      let (hostname, port) = host
         .rsplit_once(':')
         .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
         .map_or((host, ""), |(hostname, port)| (hostname, port));
      if !userinfo.is_empty() {
         continue;
      }
      if let Some(next) = rewrite_host(hostname, config, config.rules()) {
         if last == 0 {
            out.reserve(text.len());
         }
         out.push_str(&text[last..link.start + authority_at + 2]);
         out.push_str(&next);
         if !port.is_empty() {
            out.push(':');
            out.push_str(port);
         }
         out.push_str(&after[authority_end..]);
         last = link.end;
      }
   }
   if last == 0 {
      return None;
   }
   out.push_str(&text[last..]);
   Some(out)
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn strips_common_trackers() {
      assert_eq!(
         clean_links("see https://example.com/a?utm_source=x&id=2&fbclid=z#frag").as_deref(),
         Some("see https://example.com/a?id=2#frag")
      );
      assert_eq!(
         clean_links("https://example.com/a?UTM_SOURCE=x&id=2").as_deref(),
         Some("https://example.com/a?id=2")
      );
   }

   #[test]
   fn non_ascii_percent_sequences_do_not_panic() {
      assert!(clean_links("https://example.com/?x=%é").is_none());
   }

   #[test]
   fn keeps_scoped_parameters_on_other_hosts() {
      assert!(clean_links("https://example.com/?si=abc&t=1").is_none());
      assert_eq!(
         clean_links("https://youtu.be/abc?si=abc&t=1").as_deref(),
         Some("https://youtu.be/abc?t=1")
      );
   }

   #[test]
   fn keeps_trailing_punctuation_outside_the_url() {
      assert_eq!(
         clean_links("look (https://example.com/a?utm_source=x).").as_deref(),
         Some("look (https://example.com/a).")
      );
   }

   #[test]
   fn plain_text_needs_no_cleanup() {
      assert!(clean_links("no links here").is_none());
      assert!(clean_links("https://example.com/a").is_none());
   }

   #[test]
   fn preserves_untouched_links_and_encoded_query_pairs() {
      assert_eq!(
         clean_links("https://a.test/p?x=3 (https://b.test/?a=%20&%75TM_src=1&&b=é#part). https://c.test/?gclid=2&v=0").as_deref(),
         Some("https://a.test/p?x=3 (https://b.test/?a=%20&b=é#part). https://c.test/?v=0")
      );
      assert_eq!(
         clean_links("https://a.test/?x=1&fbclid=z&").as_deref(),
         Some("https://a.test/?x=1")
      );
      assert!(clean_links("https://a.test/#x?utm_source=1").is_none());
   }

   #[test]
   fn rewrites_only_matching_hosts_among_multiple_links() {
      let text = "https://a.test/ HTTP://X.COM:443/a https://b.test/p https://vm.tiktok.com/clip";
      assert_eq!(
         fix_embeds(text, &FixEmbeds::default()).as_deref(),
         Some(
            "https://a.test/ HTTP://fixupx.com:443/a https://b.test/p https://vm.tnktok.com/clip"
         )
      );
   }

   #[test]
   fn rejects_domains_that_can_inject_userinfo_or_ports() {
      assert_eq!(clean_domain("fixupx.com"), "fixupx.com");
      assert!(clean_domain("user@evil.com").is_empty());
      assert!(clean_domain("evil.com:443").is_empty());
      assert!(clean_domain("localhost").is_empty());
      assert!(clean_domain("-evil.com").is_empty());
   }

   #[test]
   fn rewrites_social_hosts() {
      let config = FixEmbeds::default();
      assert!(fix_embeds("https://example.com/a/b", &config).is_none());
      assert_eq!(
         fix_embeds("https://x.com/a/b", &config).as_deref(),
         Some("https://fixupx.com/a/b")
      );
      assert_eq!(
         fix_embeds("https://vm.tiktok.com/abc", &config).as_deref(),
         Some("https://vm.tnktok.com/abc")
      );
   }
}

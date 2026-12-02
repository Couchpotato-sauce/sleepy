//! Link rewriting: tracking parameters (`ClearURLs`) and embed-friendly mirrors.

use crate::config::FixEmbeds;

/// A URL found in a message, and the byte range it occupies.
struct Link {
   start: usize,
   end: usize,
}

fn find_links(text: &str) -> Vec<Link> {
   let bytes = text.as_bytes();
   let mut out = Vec::new();
   let mut at = 0;
   while at + 7 <= bytes.len() {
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
      if end > start + scheme {
         out.push(Link { start, end });
      }
      at = end.max(at + 1);
   }
   out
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

fn scoped_tracker(key: &str, host: &str) -> bool {
   let host = host.to_ascii_lowercase();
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

fn is_tracker(key: &str, host: &str) -> bool {
   if key.starts_with("utm_")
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
   {
      return true;
   }
   scoped_tracker(key, host)
}

fn clean_one(url: &str) -> Option<String> {
   let query_at = url.find('?')?;
   let hash = url.find('#');
   if matches!(hash, Some(hash) if hash < query_at) {
      return None;
   }
   let end = hash.unwrap_or(url.len());
   let host = host_of(url)?;
   let pairs = url[query_at + 1..end].split('&');
   let mut kept = Vec::new();
   let mut changed = false;
   for pair in pairs {
      if pair.is_empty() {
         changed = true;
         continue;
      }
      let key = pair.split('=').next().unwrap_or(pair);
      let key = percent_decode(key);
      if is_tracker(&key, host) {
         changed = true;
      } else {
         kept.push(pair);
      }
   }
   if !changed {
      return None;
   }
   let mut out = String::from(&url[..query_at]);
   if !kept.is_empty() {
      out.push('?');
      out.push_str(&kept.join("&"));
   }
   out.push_str(&url[end..]);
   Some(out)
}

/// Removes tracking parameters from every link in `text`, or `None` when
/// there is no link to inspect or no parameter to remove, so an unchanged
/// message is not copied or rewritten.
pub fn clean_links(text: &str) -> Option<String> {
   let links = find_links(text);
   if links.is_empty() {
      return None;
   }
   let mut out = String::with_capacity(text.len());
   let mut last = 0;
   let mut changed = false;
   for link in links {
      out.push_str(&text[last..link.start]);
      let raw = &text[link.start..link.end];
      let (url, suffix) = split_suffix(raw);
      match clean_one(url) {
         Some(clean) => {
            out.push_str(&clean);
            changed = true;
         },
         None => out.push_str(url),
      }
      out.push_str(suffix);
      last = link.end;
   }
   out.push_str(&text[last..]);
   changed.then_some(out)
}

fn clean_domain(value: &str) -> String {
   let domain = value
      .trim()
      .trim_start_matches("https://")
      .trim_start_matches("http://")
      .split('/')
      .next()
      .unwrap_or_default();
   if valid_domain(domain) {
      domain.to_owned()
   } else {
      String::new()
   }
}

/// A hostname with at least one label and no userinfo, port or path. The
/// rewrite inserts this value into a URL, so a stray `@` or `:` must not pass.
fn valid_domain(domain: &str) -> bool {
   domain.len() <= 253
      && domain.contains('.')
      && domain.split('.').all(|label| {
         !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
               .bytes()
               .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
      })
}

fn custom_rules(raw: &str) -> Vec<(String, String)> {
   let mut out = Vec::new();
   for part in raw.split(',') {
      let Some((from, to)) = part.split_once('=') else {
         continue;
      };
      let from = clean_domain(from).to_ascii_lowercase();
      let to = clean_domain(to);
      if !from.is_empty() && !to.is_empty() {
         out.push((from, to));
      }
   }
   out
}

fn rewrite_host(host: &str, config: &FixEmbeds, rules: &[(String, String)]) -> Option<String> {
   let lower = host.to_ascii_lowercase();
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
      if &lower == from || bare == from {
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
   let rules = custom_rules(&config.custom_rules);
   let links = find_links(text);
   if links.is_empty() {
      return None;
   }
   let mut out = String::with_capacity(text.len());
   let mut last = 0;
   let mut changed = false;
   for link in links {
      out.push_str(&text[last..link.start]);
      let raw = &text[link.start..link.end];
      let Some(authority_at) = raw.find("//") else {
         out.push_str(raw);
         last = link.end;
         continue;
      };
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
      if let Some(next) = rewrite_host(hostname, config, &rules) {
         changed = true;
         out.push_str(&raw[..authority_at + 2]);
         if !userinfo.is_empty() {
            out.push_str(userinfo);
            out.push('@');
         }
         out.push_str(&next);
         if !port.is_empty() {
            out.push(':');
            out.push_str(port);
         }
         out.push_str(&after[authority_end..]);
      } else {
         out.push_str(raw);
      }
      last = link.end;
   }
   out.push_str(&text[last..]);
   changed.then_some(out)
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

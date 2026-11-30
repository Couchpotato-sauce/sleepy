# Desktop loader audit follow-up — 2026-11-30

> Historical. The final pass is in
> [desktop-audit-2026-11-30-final.md](desktop-audit-2026-11-30-final.md).


This pass covers the two fixes added after the
[first audit](desktop-audit-2026-11-30.md): the streamed-tag decoder rename
and the build-expiry rewrite. It also reruns the workspace checks over all
four crates and the launcher.

## Unused code, imports and declarations

- `cargo test -p sleepy-quiet`: 59 passed. Clippy with
  `--all-targets --all-features -- -D warnings`: clean. Release hook and
  signature tests: 6 and 9 passed.
- No `dead_code`, `unused`, `unreachable` or `deprecated` allowance exists in
  the workspace. The only `#[allow]` is the lossless ELF address truncation in
  `image.rs`, which has a reason.
- No `TODO`, `FIXME`, `XXX` or `HACK` marker remains.
- The dependency tree is unchanged. `flub` and `object` serve the offline
  parsers, `iced-x86` serves the x86 analysis, `misstep` serves `sigscan`,
  and the loader's `libc`, `log`, `memchr`, `serde` and `serde_json` are all
  in use.
- `desktop::tag_fields`, `desktop::TagField`, `desktop::BuildExpiry` and
  `desktop::build_expiry_ok` are all read by the loader or by their
  validation; `locs` only caches their results. `sigscan check` now reports
  both locators. The added tests use the real replacement pairs and the
  expiry entry shape.

## Duplicate code

- No duplicate helper was found. `tagfield` and `expiry` share only the
  read-copy-log shape around `write_code`; their locators, validation and
  patch semantics differ.
- The tag layers are intentionally overlapping: gateway fields, HTTP bodies,
  `GUILD_TAGS*` features, Div ids, the cache migration and the decoder field
  rename each cover a different input. Removing one would reopen the path it
  covers.
- `primary_guild_id` is deliberately not in the rename list; it is a guild
  id, not the tag.

## Unsafe

Every unsafe block carries a safety comment, and the workspace lint
`undocumented_unsafe_blocks` is promoted to an error by `-D warnings`.

| New unsafe | Why it remains |
| --- | --- |
| `write_code` on the tag field literals | The loader must modify live `.rodata`; the helper merges whole aligned words and restores the page protection. The constructor runs before Discord's threads, and the replacement keeps the field length. |
| `write_code` on the build-expiry entry | The loader must redirect live code; the copied bytes are the function's own tail, the locator proves the entry shape, and no thread has started. |

The host-ABI limits recorded in the first audit are unchanged: the custom
HTTP `Bytes` vtable, the variadic open interposers and the native callbacks
still rely on the located SysV layouts and startup quiescence.

## OWASP Top 10:2025 review

| Focus | Result |
| --- | --- |
| A01/A02: access and configuration | The tag rename is gated by `declutter.serverTags`; the expiry rewrite is opt-out with `SLEEPY_NO_EXPIRY=1`. Both read the owner-only settings file and neither adds a listener or a host. |
| A03/A08: dependencies and integrity | No dependency or lockfile change. The locator seed and cache stay mode `0600`, owned by the user, read without following links and size-capped. Cached tag fields must match a known original/replacement pair and the bytes in the image; a cached expiry result must match the 9-byte entry shape and its tail. |
| A05/A06: input handling and design | The rename is same-length and never parses network data. The field-table scan is bounded by the mapped writable segments. The expiry locator scans executable segments and copies only verified bytes. |
| A09/A10: logs and exceptional conditions | A missing tag table or expiry signature logs a warning and leaves the shipped behavior. Neither path logs field values, request paths or payloads. |
| A04/A07: cryptography and authentication | Discord still owns the session and its secrets. Unchanged here. |

## Size and performance

| Measure | Result |
| --- | --- |
| Stripped loader | 1,304,216 bytes, `db9477b7…` (26,832 bytes, 2.1% above 1,277,384) |
| Seed | 23,017 bytes, `5b17cf46…` |
| Warm prepare, 3 runs | 3.80–4.58 ms, median 3.83 (first audit: 3.38 ms) |
| Build-expiry stage, warm | about 115–134 µs |
| Tag field stage, warm | about 158–195 µs |
| Cold prepare with no valid seed | 1.27 s |

The added cost is two cached locator validations and three small page writes.
No optimization profile change was made.

## Findings and residual risk

- **Fixed:** cached locator data was validated only against raw bytes; both new
  locators now also validate the static shape or the known field pairs.
- **Kept:** the layered tag filters, the per-page patch lock and the existing
  unsafe boundaries. No safe replacement exists for the live writes.
- **Residual:** the logged-in tag render and the expiry screen were not
  exercised. The offline parser follow-ups from the first audit remain. The
  host ABI is not independently certified.

# Desktop full audit — 2026-11-29

This pass covers the loader workspace, the launcher and the offline tools. The
parallel claude-codex session produced the sidebar audit
([`desktop-sidebar-audit-2026-11-29.md`](desktop-sidebar-audit-2026-11-29.md));
its findings are integrated here. It also started three scoped audit agents
(hook/sigs/sigscan, loader UI/config, packaging/docs); all three ended with
the provider's 429 usage limit before returning findings, so this document
covers those scopes from the final tree. No live client was started, attached
to or restarted.

## Applied

- **Server Boosts.** The sidebar kind-0x0a branch is unconditional, so the
  section never enters the layout vector. The builder header, row and label
  patches also run as an independent second layer, so a surface that builds
  the section directly still skips it. The old registration patch, return hook,
  raw field zeroing, 2233 boost-row/goal helpers and the experiment-based
  hoisting module are removed.
- **Voice order.** Guild `channels` arrays are sorted by `position` with the
  channel id as a stable tiebreak. Positions and the visual experiment are left
  stock. Removing `position` was rejected because the decoder maps an absent
  position to zero, not to the old value.
- **Dead code.** Removed `read_memory`, `PLUGIN_BUNDLE`, `GatewayHandler`, the
  redundant boost/shop id tables, the unused `serde_json/raw_value` feature and
  the duplicate `strip_only`/`strip_and_sort` helpers.
- **Unsafe.** Removed the non-unwinding builder detour and its raw output
  writes. Every remaining unsafe block has a safety comment; the new kind
  branch checks `is_code`, the exact bytes and the target landing site.
- **OWASP.** Blocked-host matching strips URL userinfo; request bodies over
  16 MiB skip parsing; paths are percent-decoded and dot segments resolved
  before matching; log opens reject FIFOs and non-owner files; packed
  relocation counts, groups and segment sizes are capped; staff clears publish
  the tag before the value.
- **HTTP response filters.** The host allocator locator now follows the ELF
  GOT shim and ignores a `ret` thunk that shares the next function's bytes.
  `sigscan` reports `alloc 0x970e711, dealloc 0x97113f9`; a live probe
  allocated, wrote and read memory. Fetched messages, profiles, member lists
  and `/users/@me` now lose `primary_guild`, `guild_tag` and `clan_tag`.
- **Tags.** The account object is filtered for tag keys explicitly because
  the response path skips the recursive declutter walk for `/users/@me`.
  `GUILD_TAGS` and its badge-pack features are removed from guild features.
  Unlisted gateway events with a removable field are parsed and stripped, so
  `USER_UPDATE`, `PASSIVE_UPDATE_V2` and `LAST_MESSAGES` cannot repopulate the
  cache. The Div ids `profile-guild-tag`, `shell-profile-server-tag`,
  `guild-tag-*`, `guild_tag*`, `clan-tag*` and `clan_tag*` are set to
  `display: none` so the element leaves layout.
- **Old cache.** The launcher cleans tag keys and `GUILD_TAGS` feature
  strings from `store/*/cache.sqlite` once before the app starts. It runs only
  with no client, respects `serverTags: false`, writes an owner-only marker,
  and never logs cache content. The evidence is in
  [`desktop-tags-2026-11-29.md`](desktop-tags-2026-11-29.md).
- **Launcher.** A relative `XDG_DATA_HOME` is rejected; a missing `pgrep` is
  treated as a running client instead of deleting queued logs.
- **Caches.** `locs::VERSION` is 6; the seed is regenerated for the current
  sigs source and revalidated before use.
- **Style.** Module declarations, comments and reference names follow the
  project's sentence-case and Google style rules.

## Residual risks

- The launcher still uses `pgrep` and shell path operations; a hostile
  same-user data directory is outside its trust model. Use `openat`-based
  handling if that model changes.
- `TextBlock::new` still assumes two `SharedString` arguments. The tag-first
  guards fail closed for the tested shapes, not prove the ABI.
- If a future build moves the host allocator, response body replacement falls
  back to request-only filtering and HTTP-fetched tags can return. The seed
  records both allocator addresses and revalidates them.
- The offline `file` parser caps segment sizes at 1 GiB. A malformed PE or
  Mach-O with a larger declared size reports `TooLarge` instead of allocating.
- The host panic across `extern "C"` and the staff write race described in
  [`desktop-unsafe-2026-11-29.md`](desktop-unsafe-2026-11-29.md) remain.

## Validation

- `cargo test -p sleepy-quiet`: 56 passed.
- Stable and nightly workspace Clippy pass with `-D warnings`.
- Release `phoenix-hook` and `phoenix-sigs` tests pass.
- `sigscan check`: the five documented locator misses remain; every other
  locator passes, including `host allocator`.
- Isolated starts log `boosting: section kind skipped`, `section rows skipped`,
  `section header skipped`, `label blanked` and `host allocator ready`, reuse
  the seed and exit without a fatal signal. `SLEEPY_NO_BOOST_KIND=1` exercises
  the builder layer alone.
- A copied cache sanitation run removed all tag fields from the profile
  cache, 4,562 users and 14 guilds, including `GUILD_TAGS` features, and left
  message text and button ids untouched. A `serverTags: false` run left the
  cache unchanged and wrote no marker.
- Loader `2e2c7758881611d868dfcf2508d88576197c015226d3f256587b1d01e3369be6`,
  1,303,008 bytes; seed
  `0ee96e898b00094db116dcf044ce6795d4c971d728927d3190ced1fd8056569c`,
  22,685 bytes.

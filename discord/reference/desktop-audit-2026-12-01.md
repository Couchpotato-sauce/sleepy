# Desktop loader audit — December 1, 2026

## Scope

The audit covers the tracked desktop client:

- `discord/desktop/source/crates/sleepy-quiet/` (loader)
- `discord/desktop/source/crates/hook/` and `crates/sigs/` (hook and locator support)
- `discord/desktop/native/quietctl.py` (settings and maintenance CLI)
- `discord/desktop/arch/discord-phoenix.sh` (launcher)
- `discord/desktop/install-user.sh` and `discord/desktop/arch/PKGBUILD`
- the gateway, HTTP, settings and font paths reached from the loader

The loader is a local `LD_PRELOAD` library in the user's own process. There is
no network listener, daemon, webview or JavaScript runtime. Android and
Sunbird are covered by their own notes.

## Changes reviewed

- **ElementId Div hook.** `divhide.rs` now hooks the
  `Div::id(ElementId)` monomorphization in addition to the two `&str`
  variants. The card that drew **Boost Goal** uses the ElementId path, so the
  old hooks never saw its id.
- **Boost Goal fallback.** The Guild Powerups progress card's default label is
  blanked at its own literal, anchored to the unique
  `GuildPowerups.SKILL_TREES_PROGRESS_BAR_SIDEBAR_DISPLAY_HEADER` key.
  `SLEEPY_NO_BOOST_GOAL=1` or `SLEEPY_NO_BOOST_LABEL=1` opts out.
- **Boost Goal selector.** The Guild Powerups card builder calls `.flex()`
  after `Div::id(ElementId)`, and that style call writes `display = 1` again,
  which is why hiding the id alone still left the card visible. The
  `GuildBoostGoal` selector feeds both the sidebar row and the card and
  already has a `None` path for guilds without a goal. Two no-op bytes at its
  store-lookup branch force that path, so the row and card are never built.
  `SLEEPY_NO_BOOST_GOAL=1` or `SLEEPY_NO_BOOST_ROWS=1` opts out. The id
  matcher also covers the whole `gb-*` Guild Boosting family (recommended,
  video and unapplied cards, the public-servers CTA and the get-Nitro
  prompt) and the `guild-header-coachmark` id, from the agent's surface
  inventory. The inventory's Game Servers kind `0x0c` is a separate
  experiment, not a boost surface, so it is left alone.
- **Reaction menu visibility.** The quick strip and **Add Reaction** keep the
  still PNG thumbnails that make animated custom emoji visible. Message
  reactions follow Discord's **Freeze animated images** setting; animating
  them is out of scope, and the launcher keeps the six Performance switches.
- **Image descriptor lifetime.** The ElementId detour reads ids after
  `prepare` returns, so the `Image` descriptor is leaked for the process
  lifetime instead of pointing at a stack local. The mapped segments are the
  live process executable and already live for the process.

## Storage heartbeat

Discord rewrites `device_prefs.json` about every 13 seconds during a call, a
little over 56 KiB/min. The file's own schema shows the cause:
`LAST_CLIENT_HEARTBEAT_SESSION` is a 159-character serialized session value,
not a user setting. Its setter inserts the new value into the settings map,
tests the insert's changed flag, and on a change schedules the debounced save
of the whole file.

The saver is the closure at vtable `0x1aa4ded0 + 0x18`. Its first check
upgrades the store's weak reference and, when that fails, takes the stock
early return. The loader forces that branch: `nop; jmp` keeps the original
`+0x102` displacement into the stock epilogue. The saver becomes a no-op, so
the heartbeat never queues a dirty operation, never serializes the file and
never grows the dirty queue; the in-memory session still updates, the startup
read and logout clear still work, and the ~86 user-setting callers still save
normally.

The edit is two bytes at the single site anchored on that key's RIP-relative
load. The function's own `je` and epilogue bytes are checked before the write,
and `SLEEPY_KEEP_HEARTBEAT_PREFS=1` opts out. Do not instead skip only the
save schedule, which is what an early version did: the store has already
pushed a 40-byte dirty operation plus a heap string by then, so that variant
leaks the queue during a long call and dumps it on the next real save. An
[AGY Gemini 4 Neon plan](desktop-storage-2026-12-01.md) traced the whole path
and listed the A1 and A2 alternatives; A1 is the one applied here.

The loader already sends the app's logs, `voice-logs/`, the crash queue and
`perf-run.json` to `/dev/null`. The SQLite store, settings, login and caches
are deliberately untouched. The plan's optional `perf-run.json` syscall
short-circuit was not applied because that path already writes zero bytes;
its SQLite tmpfs and WAL-throttle options were not applied because one costs
35–37 MiB of RAM and the other keeps the writes on disk anyway.

## Unused and duplicate code

- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  passes, so the default dead-code, unused-import and unused-mut lints are
  clean.
- No `TODO`, `FIXME`, `XXX`, `unimplemented!` or `todo!` markers remain.
- Each workspace dependency is used by the crate that declares it. The
  lockfile pins 23 crates.
- The 12 tag-badge sites are a checked table (`desktop/tag_badges.rs`), not
  copied branches. The hook modules share the trampoline plumbing through
  `hook_entry_with`; the remaining per-hook code is ABI-specific and not worth
  abstracting.
- The established 3-space house style is not rustfmt's default. `cargo fmt
  --check` is not a project gate and would reformat the tree; the audit keeps
  that separate from this change.

## Unsafe audit

There are 177 `unsafe { ... }` blocks. Clippy's
`undocumented_unsafe_blocks` is denied through `-D warnings`; a separate scan
found no block without a nearby `SAFETY:` comment. `unsafe_op_in_unsafe_fn` is
denied workspace-wide.

| File | Blocks | Notes |
| --- | ---: | --- |
| `http.rs` | 33 | Host layouts checked by tag, length and allocator shape; response cap. |
| `divhide.rs` | 26 | Two `&str` Div entries, one ElementId entry, style mutators, boost patches and the selector edit. |
| `hook/image.rs` | 20 | Module-memory reads and protected writes; every write is range-checked. |
| `settings.rs` | 18 | Raw GPUI builders; all static strings and located setters. |
| `shared_string.rs` | 17 | `SharedString` readers; UTF-8 and layout checks. |
| `prefs.rs` | 1 | Two-byte heartbeat-saver patch; key, `je` and epilogue bytes checked. |
| Other files | 62 | Counts, crash, gateway, text, font, config, log and stream hooks. |

The new ElementId block reads the enum discriminant and, for the `Name` and
`NamedInteger` variants only, a static SmolStr name. The name is accepted only
when its tag is `0x18` (static) and its pointer falls inside a non-writable,
non-executable image segment; .data, .bss and .got are rejected. Other
variants are ignored and their style is left alone, so an unnamed emoji or
reaction Div does not receive the system font. The hook checks the exact 2334
build, the prologue and the shared element offset before it writes the entry.
The style mutator is the same located `div_style_mut` the `&str` hooks use.

An independent AGY Claude Opus 5.5 review of the hook caught the original
`(pointer, length)` layout assumption and the writable-segment read. The
corrected decoder uses the measured 0x28-byte layout: discriminant `2` is a
SmolStr at `+8`, and `5` is a u64 at `+8` with the SmolStr at `+0x10`. A unit
test builds both variants and checks the writable-segment rejection.

## Follow-up review

A second AGY review (Gemini 4 Hydrogen, XHigh) audited the workspace for
unused code, duplication, OWASP risks, style and startup cost. The critical
lifetime and ElementId-layout findings from the Opus review were already fixed
above. These further findings were applied from the follow-up:

- The HTTP response table no longer has a lock-free count fast path. A stale
  zero could skip `take_response` and pass a filtered response through; the
  poll detour now always locks, and the cap is 256 entries with the same
  60-second cleanup.
- The DM badge detour caps the host id length before making a slice, and the
  tally uses a saturating add.
- The launcher refuses a loader that is a symlink, owned by another account,
  or group/world-writable; it also checks the settings helper's directory.
  The crash and voice-log cleanup uses the same safe-directory check.
- `quietctl.py` skips symlinked preference files without raising
  `NotImplementedError`, and one non-regular profile cache no longer stops the
  remaining profiles.
- `quiet.json`, the locator cache and the font cache force `0600` after
  creation and use a nanosecond temp name; a failed locator write removes its
  temp file.
- `crates/sigs/build.rs` emits a rerun line for every locator source file, so
  a change under `src/desktop/` cannot leave `phoenix_sigs::SOURCE` stale.
- `clean_path` folds empty segments, and the API and blocked-host matches trim
  a trailing FQDN dot. The dead `/scienc0` entry is removed; `/science` stays
  with `notrack` so the badge policy still applies.
- The installer checks for a 64-bit little-endian `ET_DYN` x86-64 header, not
  only the magic and machine.

The follow-up also listed lower-priority items that remain: the locator
structs carry fields that are validated but never read, three modules keep
similar private-file writers, runtime detours do not wrap host panics, the
`SharedString` reader caps labels at 127 bytes, and the hard `BLOCKED_PATHS`
list intentionally runs before the `notrack` and `declutter` switches. These
are recorded here rather than changed in a security pass.

## OWASP review

| Category | Verdict | Evidence |
| --- | --- | --- |
| A01 Broken access control | Low | Hooks run only when `/proc/self/exe` is `discord-phoenix`; cache and seed are user-owned and checked. |
| A02 Cryptographic failures | Low | The loader has no cryptography or key storage. Discord owns the token and the `0600` secrets file. |
| A03 Injection | Low | Gateway and HTTP bodies are capped; URL matching uses the exact Discord authority and `/api/vN/` path; embed domains are validated. |
| A04 Insecure design | Low | No JavaScript runtime, second host or plugin catalog; unsafe seams have checked tags and lengths; absolute environment paths only. |
| A05 Security misconfiguration | Low | Installer uses `umask 077`; settings, seed, locator cache and font cache are `0600`; logs default to `/dev/null`. |
| A06 Vulnerable components | Not fully checked | `Cargo.lock` pins every crate; `cargo audit` and `cargo deny` are not installed in this environment. |
| A07 Authentication failures | Not applicable | Discord owns the session. |
| A08 Software and data integrity | Low | Seeds are keyed to the image and `locs::VERSION`, revalidated and opened without symlinks; cache writes are atomic and private. |
| A09 Logging and monitoring | Low | Default log is off; UI id logging replaces digits; tokens, headers and payloads are never logged. |
| A10 SSRF | Low | HTTP filtering recognizes exact Discord hosts; unrelated URLs pass through untouched. |

### Residual risks

- The ElementId hook trusts the host's id-struct pointer. The exact build ID,
  prologue and element-offset checks bound it; a future build needs a new
  check, not a new assumption.
- Only static SmolStr names (`tag 0x18`) are decoded; inline and heap names
  are ignored, so an unnamed emoji or reaction Div keeps its host font. A
  future build needs the 0x28-byte layout and the `2`/`5` discriminants
  re-checked.
- Path matching decodes percent escapes and resolves dot segments; a
  double-encoded or non-ASCII variant could still miss a blocked route.
- The hard `BLOCKED_PATHS` list drops known analytics, promo and shop routes
  before the `notrack` and `declutter` switches. That is deliberate;
  `/science` stays with `notrack` so the badge policy still applies.
- The launcher resolves `pgrep`, `stat`, `find`, `mktemp`, `install`, `od`,
  `tr`, `cmp` and `readlink` through `PATH`. A compromised `PATH` can influence
  maintenance, but not the loader's later writes.
- A restart within 30 minutes of the last one gets a fresh analytics
  heartbeat UUID because the saver is skipped; the in-process UUID stays
  consistent and no login, gateway or voice state depends on it.
- The `GuildBoostGoal` selector edit hides the boost goal surface for
  every guild, including a guild where you might want to see it. That is
  the requested Server Boosts removal; the env opt-outs restore stock.
- `cargo audit` was not available. Run it in CI or when the tool is installed.

## Startup, size and memory

Measurements use the released library, the 2334 fixture and `bwrap` with no
network or display. Warm runs use the regenerated seed (28 results, cache key 17).

| Measure | Previous loader | This loader |
| --- | ---: | ---: |
| Stripped size | 1,312,568 bytes | 1,316,136 bytes |
| Seed | 22,720 bytes, 23 results | 22,877 bytes, 25 results |
| Warm prepare, median | 4.70 ms | 5.07 ms |
| Warm prepare range | 4.60–4.98 ms, 5 runs | 4.90–5.36 ms, 5 runs |
| Warm peak RSS, headless | 67,858 KiB (prior audit) | 58,508–82,092 KiB |

The 3,568-byte growth over the menu-only loader is the ElementId hook, its
layout decoder and the Boost Goal literal fallback. The 19,296-byte growth over
the pre-reaction 1,296,840-byte loader is the reaction-image feature plus these
patches. The warm prepare cost rose by about 0.37 ms; the new scans are
cached. The audit-time loader was `79f47f98…` and the seed was `ec71558a…`.

A later revision added `skip_boost_goal_row`, which finds the sidebar
`boost-goal` row's `test`/`je` guard before its `lea` and makes the skip
unconditional, and kept the label fallback. It was `6c6ad3c9…` at 1,317,408
bytes with a 26-result seed.

The current revision adds the heartbeat prefs patch and the `GuildBoostGoal`
selector patch described below. It is `9baa75fc…` at 1,320,920 bytes with seed
`15617773…` at 23,000 bytes and 28 results (cache key `17:…`). An isolated
start logs `boosting: goal selector returns none`, `boosting: goal row
skipped` and `prefs: heartbeat setter skipped`; a second start reuses all 33
cached locators in 4.93 ms and finishes prepare in 5.14 ms. The seed carries
the new scans, so a normal start does not re-scan the executable.

The live logged-in client at 21:10 reported 383,732 KiB RSS, 347,132 KiB PSS,
106,960 KiB anonymous and 276,764 KiB file-backed, with no swap. The GPU
reported 1,748 MiB in use system-wide; the loader allocates no GPU memory, so
that figure is not attributable to it. Linux owns page reclaim.

No safe further size cut was found. `panic = "abort"` saves about 64 KiB but
loses `catch_unwind`; a full `opt-level = "z"` raises warm prepare to about
17 ms; lld ICF saves about 8 KiB; a seed-only loader breaks every Discord
update until a new seed ships. `MADV_DONTNEED` over live mappings and a trim
thread stay forbidden.

## Launcher

The rootless install and the package both replace files by rename, so a
running client keeps its old inode. The launcher checks an absolute `HOME`,
`XDG_DATA_HOME`, `SLEEPY_LOG_PATH`, app root and loader path; refuses a
non-ELF loader; creates and checks user-only data and cache directories; copies
the root-owned seed atomically; and runs maintenance only when no client is
running.

The settings helper costs 18.5 ms median, mostly interpreter startup. Python
`-S` and `-E` do not change it materially. A warm launcher with a client
present remains about 31 ms. Skipping the helper would require caching the
`excludeH265` decision outside `quiet.json`; that is a protocol change, not a
safe local edit.

## Validation

- `build.sh`: 81 debug tests (7 hook, 12 sigs, 62 quiet, including the
  ElementId decoder test) and 19 release hook/signature tests pass; debug and
  release Clippy are clean.
- `python3 -m unittest discover -s discord/desktop/tests`: 13 pass.
- `check-fixture.sh`: all required locators pass; the five known misses are
  unchanged.
- `check-reaction-images.sh`: the menu-only PNG route, all three animation
  argument writes, non-menu animation and the stock opt-out pass.
- Isolated start with the current loader: ElementId hook installed, Boost
  Goal label blanked, the `boost-goal` row skipped, the goal selector forced
  to `None` and the heartbeat setter skipped. A cold start found 28 locators
  in 1.18 s and wrote the 28-result seed; a warm start reused all 33 cached
  locators in 4.93 ms and finished prepare in 5.14 ms.
- The loader and seed are installed at `~/.local` and in the
  `discord-phoenix 0.1.0.2334-2` package; both copies hash
  `9baa75fc…` and `15617773…`.
- Shell scripts pass `sh -n`; `quietctl.py` compiles.

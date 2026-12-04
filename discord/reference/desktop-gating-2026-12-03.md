# Desktop Phoenix loader compile-time version gating — 2026-12-03

Status: historical. Written for the 2383 target; superseded by the 2498 bump
(see `desktop-2498-2026-12-03.md`). The gating approach still applies.

## Scope

Implemented audit recommendation 1 from
`discord/reference/desktop-audit-2026-12-03.md`: compile-time version
selection for the desktop loader. This is a bounded refactor. No other audit
findings were changed. `TASKS.md` was not edited. No loader was installed and
no client was restarted.

## What changed

### Cargo features

Added mutually exclusive build-target features to `phoenix-sigs` and
`sleepy-quiet`:

| Crate | Default | Features | Notes |
| --- | --- | --- | --- |
| `phoenix-sigs` | `phoenix-2334` | `phoenix-2334`, `phoenix-2383`, `multi-version = ["phoenix-2334","phoenix-2383"]`, `file`, `sigscan` | Compile guards reject no selection, `2334+2383` without `multi-version`, and `multi-version` missing either base feature. |
| `sleepy-quiet` | `phoenix-2334` | `phoenix-2334`, `phoenix-2383`, `multi-version = ["phoenix-2334","phoenix-2383","phoenix-sigs/multi-version"]`, `file-bench` | Forwards to `phoenix-sigs` with `default-features = false`. Same compile guards. |
| `sigscan` | n/a (bin) | depends on `phoenix-sigs` with `default-features = false, features = ["file","multi-version","sigscan"]` | Offline diagnostic always sees both 2334 and 2383 locator shapes. |

`build.sh` now builds the shipped loader as 2334-only and builds `sigscan`
separately with multi-version. It does not use a workspace-wide
`--all-features` build for the loader artifact, avoiding Cargo feature
unification into `sleepy-quiet`.

### Gated 2334-only exact-build code

`phoenix-sigs`:

- `desktop/store_persist.rs`, `desktop/tag_badges.rs`,
  `desktop/reaction_images.rs` are compiled only for `phoenix-2334` or
  `multi-version`.
- `LINUX_2334_BUILD_ID` and `is_2334()` are gated to `phoenix-2334` or
  `multi-version`.
- Added `is_2383()` placeholder for `phoenix-2383` builds; it returns `false`
  because no Linux 2383 build ID or exact 2383 patch recipes are verified.
- `settings_section()` keeps the 2334 `mov bl, [r15+disp32]` shape in all
  targets; the 2383 in-place `cmp byte ptr [r15+disp32], imm8` fallback is
  compiled only for `phoenix-2383` or `multi-version`.
- `parent_children_push` keeps the 2383-aware sibling search in all targets;
  the 2334 fixed-position fallback is only used when `is_2334()` is compiled and
  matches.

`sleepy-quiet`:

- `store_persist`, `tag_badges`, `emoji_url` (reaction still previews), and
  `prefs` (heartbeat saver) modules are compiled only for `phoenix-2334` or
  `multi-version`. 2383-only builds log clear skip messages naming the gap.
- `divhide` 2334 fixed boost/goal DOM patches are moved into a
  `boost_2334` module gated by `phoenix-2334` or `multi-version`: boost goal
  selector, boost-goal row, boost section kind/header/row/label blanks. 2383-only
  builds log a clear skip message when server boost hiding is enabled.
- Generic Div id hide/font hooks, HTTP/gateway filters, pending counts,
  composer/stream shape-located hooks, settings, and shape-located build expiry
  remain compiled in all targets.
- The emoji host-font exemption is enabled on 2334 when `is_2334()` matches; it
  is disabled at compile time on 2383-only builds.

### Locator cache key

`locs::VERSION` was bumped from 19 to 20. The locator cache key now includes the
selected build target (`2334`, `2383`, or `multi`), the sigs source hash, file
size, and build ID. This prevents reusing a seed across build targets.

## Feature matrix

| Command | Expected result |
| --- | --- |
| `cargo check -p sleepy-quiet --no-default-features --features phoenix-2334` | Pass. Default 2334 behavior. |
| `cargo check -p sleepy-quiet --no-default-features --features phoenix-2383` | Pass. 2334-only exact patches compiled out; startup logs 2383 gaps. |
| `cargo check -p sleepy-quiet --no-default-features --features multi-version` | Pass. 2334 exact patches and 2383-tolerant locator shapes compiled in. |
| `cargo build --release --target-dir target -p sleepy-quiet --no-default-features --features phoenix-2334` | Builds shipped 2334 loader. |
| `cargo build --release --target-dir target -p sigscan` | Builds multi-version offline diagnostic checker. |

## Validation

Ran from `discord/desktop/source` on 2026-12-03:

| Command | Result |
| --- | --- |
| `cargo check -p sleepy-quiet --no-default-features --features phoenix-2334` | Pass. |
| `cargo check -p sleepy-quiet --no-default-features --features phoenix-2383` | Pass. |
| `cargo check -p sleepy-quiet --no-default-features --features multi-version` | Pass. |
| `cargo test -p sleepy-quiet` | Pass: 61 passed, 0 failed. |
| `cargo clippy -p sleepy-quiet --all-targets -- -D warnings` | Pass. |
| `cargo test --release -p phoenix-hook -p phoenix-sigs` | Pass: phoenix-hook 15 passed; phoenix-sigs 15 passed; doc-tests 0. |
| `cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings` | Pass after making `is_2383` const and removing sigscan 2383-only cfg noise. |

### 2334 sigscan check

Built 2334-only loader and multi-version sigscan, then ran:

```sh
./target/release/sigscan ../../build/desktop-current/root/usr/bin/discord-phoenix check
```

Result: the same five known misses only:

- `wayland frame`
- `settings label`
- `message body`
- `message context menu`
- `native text fields`

All other locators reported `ok`, including `reaction images`, `server tags`,
`store persist`, `gpui builders`, `build expiry`, and `settings section`.

### 2383 sigscan check

Ran:

```sh
./target/release/sigscan ../../build/desktop-2383/squashfs-root/usr/bin/discord-phoenix check
```

Observed misses/gaps (not fixed here):

- `reaction images` — no verified reaction preview for this build.
- `server tags` — no verified badge branches for this build.
- `wayland frame` — known miss.
- `store persist` — no verified store persist sites for this build.
- `settings label` — known miss.
- `gpui builders` — `push_any None, str_into_any None`.
- `message body` — message body builder matched 0 times.
- `optimistic delete` — optimistic delete matched 0 times.
- `message context menu` — MessageContextMenu channel_id offset not found.
- `native text fields` — FieldState::new thunks matched 0 times.

These confirm the audit's 2383 gap list: GPUI builders, server tags, store
persist, reaction images, and optimistic delete/message body/native text field
shape drift remain unresolved.

## Size and performance

| Artifact | Size | Notes |
| --- | ---: | --- |
| Built 2334-only `target/release/libsleepy_quiet.so` (before strip) | 1,521,664 bytes | Release build with `--no-default-features --features phoenix-2334`. |
| Stripped 2334-only loader copy (`/tmp`, not installed) | 1,200,704 bytes | `strip --strip-all`; not copied to `discord/desktop/native/libphoenix.so`. |
| Current shipped `discord/desktop/native/libphoenix.so` | 1,200,768 bytes | Left untouched. |

I did not run a full `SLEEPY_PROFILE` warm-prepare measurement against a live
client in this session. I ran `sigscan/examples/time_locators` against the
2334 binary as a locator-timing proxy; the summed selected locator timings were
~428 ms median across three runs, which is not comparable to the loader's warm
prepare metric. The 2334-only build keeps the same default feature selection as
before this refactor, and the 2383-only build compiles out the 2334 fixed patch
modules/installers listed above.

## Remaining 2383 gaps

Linux Phoenix 2383 is **not fully supported**. The 2383-only feature compiles and
skips unsupported 2334 exact patches with clear logs, but the following remain
open until verified against a real 2383 binary:

- GPUI builder discovery gaps (`div_push_any`/`str_into_any` and related builder
  shapes used by settings/runtime UI hooks).
- Server tag badge fixed branches.
- Store persist debounce/cache immediates.
- Reaction still-preview/animation patch sites.
- Optimistic delete, message body, message context menu, and native text field
  locators.
- Heartbeat prefs saver and fixed boost/goal DOM patches.

Do not claim 2383 support from this refactor; it only adds compile-time
selection and safe 2383 compile-time degradation for the known 2334-only exact
patches.

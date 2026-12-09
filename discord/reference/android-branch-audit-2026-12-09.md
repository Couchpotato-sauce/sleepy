# Android branch audit, December 9, 2026

## Scope

Read-only review of the `android` branch tree for desktop leftovers, dead and
duplicate code, unsafe code, unused dependencies, OWASP ASVS concerns and
Google style. The review covered the patch suite, the native sink, the Java
settings activity, the Python tools and the reference notes.

## Desktop leftovers

The only tracked desktop tool was `discord/tools/plugin_set.py`, an
Equicord/desktop helper under `~/Desktop` and `discord-phoenix/quiet.json`;
it is removed. Several older reference notes mix Android and desktop evidence
(the November audits and session logs), so they stay as history rather than
being deleted with the Android evidence they also carry. The branch has no
`discord/desktop` tree, no desktop loader, no GPUI sources and no
`libphoenix` paths.

## Applied

- Removed seven duplicate Hermes target keys that silently overwrote
  themselves in `discord/patches/core.py`: `42864`, `42866`, `50601` (twice),
  `68678`, `64148` and `50654`. Every repeated key mapped to the same name, so
  the patch output is unchanged.
- `discord/tools/apkmirror_dl.py` now prints the downloaded file's SHA-256 and
  fails before writing when `APKMIRROR_SHA256` is set and does not match.
- `discord/tools/verify-splits.sh` checks the downloaded splits against
  `SHA256SUMS` before unlock and decode; a missing or mismatched file fails
  closed.
- The unlock stage refuses plugins, drops the desktop plugin-directory
  fallback, resets a dirty toolchain checkout before applying the tracked
  patches, and fails when a tracked patch is missing.
- `check-no-js.sh` also scans every shipped library for QuickJS engine
  symbols, and `03-build.sh` runs the gate on reused and new APKs.
- `03-build.sh` rejects an output name with a path separator or other unsafe
  character.
- `decode_ops` stops one op past `MAX_FILTER_OPS`, so a 16 MiB frame of tiny
  ops cannot allocate millions of `Op` values; the caller still fails closed.
- `filter_ops_with_flags` drops the UI-tree lock before encoding and logging,
  shortening the critical section on busy call batches.
- A batch carrying a call-view, video-call, screen-share, PiP or screenshare
  marker is forwarded untouched. This is a defensive guard for the call/PiP
  black screen; a device trace is still needed to prove the stock HWUI path is
  not the cause.
- Removed the unreachable 358.3 Hermes stub tables (`patch_js`,
  `patch_js_extra`, `patch_js_feature_removal`), their `.hasm` images, the
  remap and Hermes test tools, and the ten manifest options that only those
  tables read. The manifest is 11 patches; `EXTERNAL_BROWSER` is the only
  toggle. The patch suite still applies 64 targets with 0 failures.

## Docs corrected

- The top-level README now names 359.4 (`359204`), `tree_manifest.py`, and the
  current skill notes the 359204 build with the current rebase note.
- The `sleepy-android` skill dropped the stale 358204 paths and title, the
  `ic_mana_*` icon claim, the removed opacity/scale hide props, and the
  unconditional `MESSAGE_CREATE` claim.
- `phoenix.py` no longer repeats its egress sentence.

## Reviewed and left as designed

- **Keychain:** `discord/patches/keychain.py` removes the Keystore wrapping
  and stores the secure-storage data key in app-private preferences. This is
  an availability trade-off, documented in the file; the app already runs
  with a root-level patch and the key never leaves the private directory.
- **Non-atomic writes:** several patch tools write in place. The build
  regenerates its outputs, and `blocklist.py` is the model for an atomic
  replacement if a failure ever leaves a partial artifact.
- **Installer trust:** `install-phone.sh` verifies the APK with `apksigner`
  and requires `CN=sleepy`, then compares the installed package's certificate
  when it can. A fresh install has no installed certificate to compare, so the
  CN check is the only identity signal there.
- **Hook robustness:** the hook patches recover poisoned mutexes and pass
  through on panic. That keeps the host alive; it does not promise the
  hooked state is fully rolled back.
- **Duplicate stub constants:** `core.py` defines the same NOOP/TRUE/FALSE
  shapes in two patch phases. They are equivalent and small; folding them is a
  refactor, not a behavior fix.
- **Mixed historical notes:** the November audits and session logs carry both
  Android and desktop evidence. They stay as history; only the pure desktop
  `plugin_set.py` was removed.

## Docs corrected, second pass

- The top-level README now points at `patches/native/quiet-src` as the sink
  source, lists all eight patch scripts, reports the current APK and sink
  sizes with 58 host tests, and replaces the 357.6 limits with the 359.4
  native-sink limits. The `PHOENIX_ENABLE_OTA` bypass instruction is gone:
  `core.py` pins the bundle unconditionally, and there is no enable option.
- A second Stealth Glyph pass found no broken relative links and confirmed
  `manifest.json` (11 patches, one option), `options.json`, `OPTIONS.md` and
  `02-patch.sh` agree.

## Sink hot path, second free audit

A read-only SubQ pass read the whole sink and found no dead production code:
every `NodeInfo` field, constant and helper is read, and the gateway-only
config fields plus the `sigs` dependency are used by `gateway.rs`. It ranked
these costs, deferred until a device trace can show which ones matter:

- Each `Children`/`ChildEdits` child id enters `touched`, then `resolve_hidden`
  does an ancestor walk and a downward clone-walk per id; a wide list is
  near-quadratic before the fixed-point loop starts.
- Six fixed-point rounds repeat the same subtree walks without memoization.
- Recursive walks carry a `Vec<i32>` and use linear `contains` for the seen
  set, reallocating it per call.
- `id_props` rescans all props for three keys on the order of 25 times per
  node.
- The full op list is deep-cloned into `out_ops` before the batch is known to
  have changed, so an unchanged batch pays a clone and then takes the
  `Action::Pass` path.
- `UI_TREE` is held across resolve, rename and cloning; child lists are cloned
  two or three times per children op; hidden nodes rebuild a 27-prop list and
  call `set_prop` per key.
- `Cargo.toml` has no committed `[profile.release]` tuning; keep
  `panic = "unwind"` because the sink uses `catch_unwind`.

## Gates

`python3` compiles `core.py` and `apkmirror_dl.py`, and no duplicate string
keys remain in `core.py`. `verify-splits.sh` matches the 359204 splits, the
strengthened `check-no-js.sh` passes the built APK, and the host build of the
updated sink passes all 58 tests. The official NDK r28c was fetched and the
arm64 sink rebuilt (`02ec9728…`, 565,352 bytes); the unsigned APK is
`d8059927…` (267,154,984 bytes) and the no-JS gate passes. Sleepy Signer signed
it as `b68ba196…` (268,334,722 bytes) and installed it over `com.discord` at
21:01; run the call, PiP and channel-switch checks on this build.

## Second pass: call and PiP leads, December 9, 2026

A second read-only audit supplied eight leads. Each was verified against
`quiet-src/src/lib.rs` and its tests before any change. Supported fixes
shipped; the rest are recorded here with the code evidence, so a later
device trace can reopen them.

- **`touches_call_surface` missed mixed-case and unseparated ids — fixed.**
  The prefilter roots and the eleven markers matched lowercase bytes only,
  and every marker was hyphenated, so `CallView`, `CallTile` or `PIPWindow`
  would not forward even after a case-insensitive compare. Matching is now
  ASCII case-insensitive for roots and markers, and the unseparated forms
  (`callview`, `calltile`, `videocall`, `pictureinpicture`, `pipwindow` and
  the rest) are explicit markers. A follow-up SubQ pass found the remaining
  gap; the added tests cover both spellings. Forwarding more batches is the
  fail-safe direction; no ids were guessed.
- **Prop-count overflow mutated the mirror — fixed.** The `u16::MAX` prop
  check ran after `filter_segment`, so a forwarded original frame could
  leave hidden and detached state recorded for nodes the host showed. The
  check now runs on the decoded ops before the tree is touched, with
  headroom for the hide and anim-stop props a hide can add; the late check
  stays as a safety net and now clears the mirror if it ever fires.
- **Streaming parents could lose children — fixed, narrowly.**
  `can_detach_children` now refuses parents with a stream id or an excluded
  subtree. A `protected` guard was tried and rejected: seven existing tests
  (profile header, DM and channel rows, pop-out tags) rely on protected
  containers detaching hidden tag children to collapse the gap, and that
  behavior is device-verified. Call-participant parents without a stream id
  or excluded mark remain detachable; a hidden child there still needs a
  promo, decoration or tag match first.
- **Hidden nodes with real media lost their source — fixed.**
  `collect_descendants_hidden` already refuses protected, avatar, banner,
  excluded, stream-id and non-cosmetic-media children, and the
  decoration/tag hits already refuse real media. The gap was at apply
  time: a node hidden by a promo match kept `strip_media` when its kind was
  an image or animation. Media stripping and anim stopping now both skip
  nodes with non-cosmetic media, a stream id or a protected surface. The
  zero-size hide props still apply.
- **`SLEEPY_ROW` id reuse — fixed for Create.** Delete, Root, prune and
  the cap paths already clear the row. A fresh `Create` reusing the row id
  for an unrelated node now clears it too, because only a Create carries
  full props; partial Updates can neither clear nor be mistaken for reuse.
- **`UI_TREE` lock hold — mostly stale, no change.** Decoding happens
  before the lock, and the lock is dropped before encoding and logging.
  The remaining calls under the lock are `hook::jni::listen`, which is a
  single atomic counter increment in the hook crate, not a lock or a JNI
  round trip, so it cannot stall the UI thread beyond the filter work
  itself. The filter work on a large voice-switch batch is bounded by
  `MAX_FILTER_OPS`, `MAX_UI_BATCH` and the tracked-node caps, which fail
  closed to pass-through.
- **Sticky cosmetic/promo flags — deferred, by design.** `upsert_props`
  ORs flags because Updates carry partial props; clearing a flag on an
  Update that omits the original id would unhide nodes the host only
  delta-updated (the persistence tests cover exactly this). Flags reset on
  Create, Delete, Root and revive. A voice-channel switch that reuses an
  id through Updates only is the residual risk; reopen it only with a
  device trace showing the reuse.
- **`filter_invoke` substring needles — deferred, no evidence.** Path
  needles require an API-looking frame and hosts are exact telemetry,
  storefront and attribution names. No code or test shows a voice or RTC
  host call carrying one of those needles, and invoke frames must not be
  logged to look for one. An RTC exemption guessed here could pass real
  telemetry; reopen only with a privacy-safe frame sample.
- **Call batches are not mirrored — accepted as fail-safe.** A forwarded
  call batch never enters the mirror, so later batches cannot detach or
  hide its nodes through stale state; the cost is that later unmarked
  batches for the same ids start from an empty mirror entry, which errs
  toward showing, not hiding. Upserting call batches without filtering
  would let a later unmarked batch hide a live tile, so it needs a design
  and tests before it ships.

## Dependencies and dead code, second pass

- `quiet-src/Cargo.toml` keeps all five dependencies: `hook` (registry,
  JNI listen, settings launch), `serde` with `derive` (`FileConfig`),
  `serde_json` (config and gateway), `memchr` (`memmem` plus `memchr2` in
  the case-insensitive search) and `sigs` (`gateway.rs` registry access).
  No feature is unused and nothing was added. `panic = "unwind"` stays in
  the workspace patch under `patches/native/`; the sink crate carries no
  profile of its own.
- An AST scan of every patch and tool script found no unused top-level
  function, constant or import. The duplicated `smali_dirs` and
  `build_version` helpers stay: `02-patch.sh` runs each script with
  `python3 -I`, which removes the script directory from `sys.path`, so a
  shared helper import would fail.
- Removed `discord/scripts/notify.sh` and `discord/tools/apkmirror_recon.py`:
  no script or document references either. `apkmirror_dl.py` stays as the
  documented-style manual downloader with its SHA-256 pin, and
  `telemetry_audit.py` and `verify.sh` stay because the README documents
  them.
- Current docs (README, SOURCE, OPTIONS, manifest, skill notes) describe no
  removed feature as live; Hermes, QuickJS, remap and `plugin_set` appear
  only as removals or negations. Historical changelog entries are unchanged.

## Gates, second pass

The sink source was copied into the already-set-up phoenix-unlock
workspace (its standard sync, no reset) and `cargo test -p quiet` passes
58 tests, including four new ones (`streaming_parent_keeps_hidden_children_in_its_list`,
`hidden_node_with_real_media_keeps_its_source`,
`oversized_prop_batch_forwards_without_mutating_the_mirror`,
`recreated_sleepy_row_id_clears_the_stale_row`) and mixed-case call-surface
ids. `cargo clippy -p quiet --no-deps -- -D warnings` passes. No APK was
rebuilt, signed or installed; the arm64 `libplg.so` in `patches/native/`
is now older than the source and needs `build-quiet.sh` before the next
patch run. Device call, PiP and channel-switch checks remain open; no
device trace was available to this pass.

## Final sweep, docs and dead metadata

A final Ember pass found no unused imports, dependencies or dead constants,
and a short list of stale claims. Corrected:

- `CLAUDE.md` now lists `libapp-gate.py` in the patch stage and says the sink
  verifies the gateway anchor from `READY_SUPPLEMENTAL` on 359204, where
  `MESSAGE_CREATE` and `MESSAGE_UPDATE` are absent.
- `AGENTS.md` lists `libapp-gate.py` and `libapp-gate.mjs`.
- `README.md` says the settings activity goes into the next free
  `classesN.dex` (classes5 on this tree) and that silence and sticker filters
  run on message create and update events.
- `manifest.json` no longer describes a Phoenix telemetry gate the current
  scripts do not patch, and the `calls`, `media` and `sleepy` categories are
  removed because no patch uses them. `OPTIONS.md` was regenerated.
- `native-sink.py` and the sink module doc now name `libjnigraphics.so`; the
  unreachable `liblog.so` candidate and the duplicated `set_string_prop`
  helper are gone.
- `core.py` drops the always-true `is_3583_plus` branch and two unused `ok_`
  writes; `settings.py` and `blocklist.py` docstrings name 359.4.

The sink and APK were rebuilt after the code changes; the current sink is
`02ec9728…` (565,352 bytes) and the unsigned APK is `d8059927…`
(267,154,984 bytes), with 58 host tests passing.

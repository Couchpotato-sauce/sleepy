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
  sizes with 54 host tests, and replaces the 357.6 limits with the 359.4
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
updated sink passes all 54 tests. The official NDK r28c was fetched and the
arm64 sink rebuilt (`e5065948…`, 564,784 bytes); the unsigned APK is
`443bb2b4…` (267,154,416 bytes) and the no-JS gate passes. The phone still has
the previous signed build; sign the new unsigned APK with Sleepy Signer, then
run the call, PiP and channel-switch checks.

# Phoenix 2498 final release verification

**Verdict: Ship the staged `0.1.0.2498-5` package for the owner. Do not ship `-4` as this release.** The final loader and package match, and the offline gates pass. This does not certify logged-in rendering. No installed file or running Discord process changed.

## Blockers resolved

| Finding | Resolution |
| --- | --- |
| The proposed banner jump enters the panic path for a required tab slot. | Remove that jump. Keep the banner data and asset filters. |
| The proposed effect jump skips non-cosmetic app-button logic and does not remove the built effect child. | Force the earlier effect-specific absent branch. Leave the app-button branch stock. |
| The startup asset and branch edits ignore your cosmetic and server-tag opt-outs. | Gate the edits at startup by the corresponding settings. Tag assets follow **Server tags** independently. |
| A symlink at `media` or `media/public` can redirect the purge outside the cache. | Check the cache parent directories before traversal and test both symlink cases. |
| The staged loader and the `-4` package carry different loader builds. | Build `-5` and compare the archived loader, seed, helper, launcher, and host against their staged inputs. |

## Patch evidence

The fixture is the Linux x86_64 ELF at `discord/build/desktop-current/root/usr/bin/discord-phoenix`, version `0.1.0-dev.20261202182935.gd033504`, with build ID `d4213d3f6d595e3b8798256a4025d5789dfa1351`. The executable and read-only load segments have matching file offsets and RVAs for these sites. All 13 proposed old byte sequences match the ELF, and the proposed replacements keep their lengths and branch destinations. That is necessary but does not prove that the branch is safe to force.

| RVA | Stock → proposed bytes | Evidence and final disposition |
| --- | --- | --- |
| `0x027190e3` | `/avatar-decoration-presets/` → `/avatar-decoration-presenX/` | Read-only preset URL literal; keep. |
| `0x027347e2` | `/clan-badges/` → `/clan-badgeX/` | Read-only clan-badge URL literal; keep under **Server tags**. |
| `0x024db240` | `guild-tag-badges` → `guild-tag-badgeX` | Read-only guild-tag asset name; keep under **Server tags**. |
| `0x027a5a10` | `/avatar_decorations/` → `/avatar_decorationsX` | Read-only underscore media-proxy literal; keep. |
| `0x026e591e` | `/banners` → `/bannerX` | Read-only banner URL fragment; keep, with the shared banner scope noted below. |
| `0x027190c7` | `/banners` → `/bannerX` | Second banner URL fragment; keep. |
| `0x0274121c` | `/banners` → `/bannerX` | Third banner URL fragment; keep. |
| `0x0748555a` | `avatar-decoration-presets` → `avatar-decoration-presenX` | Read-only CDN asset-kind name; keep. |
| `0x07485591` | `clan-badges` → `clan-badgeX` | Read-only CDN asset-kind name; keep under **Server tags**. |
| `0x074855ab` | `banners` → `bannerX` | Read-only CDN asset-kind name; keep, with the shared banner scope noted below. |
| `0x0c326f4b` | `74 35` → `eb 35` | Both target `0x0c326f82`. `test rax, rax` checks the borrowed `AvatarDecorationAt` result; the missing-state jump at `0x0c326f38` also goes there. The fallback supplies a null decoration argument and initializes the same result slot as the decorated call before the common layout at `0x0c326f9d`. Keep. |
| `0x0cc4f15a` | `0f 84 e7 01 00 00` → `e9 e8 01 00 00 90` | Both target `0x0cc4f347`. The `profile-effect` call already populated its child at `[rsp+0x70]`; the common layout still reads that child. The skipped block references `BotUserProfileAddOrOpenAppButton` at `0x0cc4f18e`. Reject. |
| `0x0ce08b68` | `0f 84 e9 09 00 00` → `e9 ea 09 00 00 90` | Both target `0x0ce09557`. The lookup reads `profile-banner-tab-slot`, not a banner asset. A null result or a type mismatch (`0x0ce08b96`) reaches a failure call with `read` and the `TabSlotAnchors` type, followed by `ud2`. Reject; do not skip the required layout. |
| `0x0cc4f077` | `0f 84 b4 00 00 00` → `e9 b5 00 00 00 90` | Final effect replacement. Both target `0x0cc4f131`. The stock `-1` sentinel check precedes the `profile-effect` child builder. The jump skips only that builder and zeroes the optional child slot, then rejoins before the app-button predicate. It does not modify the source effect value or bypass the common layout. Keep. |

The final table contains ten data edits and two branch edits. `prepare()` compares all 20 build-ID bytes with `is_2498` before reaching it. The patch loop compares each full stock byte sequence before writing, so a mismatch leaves that site stock. One skipped site does not authorize or disable another. The build ID guards compatibility; it is not an authenticity check against an already-modified process.

## Locator cache and VA scaler

- GPUI builders and style offsets enter the in-memory memo only after `get_validated` succeeds. The first lookup checks function entries and the `div_new` call and `Location` edges, or checks the style intervals and the anchored Debug function digest. Memoized values contain addresses and numbers, not borrowed image bytes. The cache mutex is not held across scanning, validation, or nested locator calls.
- The production constructor uses one main executable that stays mapped. In a sequential `load` → lookup → `save` session, `load` replaces the memo and `save` takes it out of the mutex. The file benchmark has a separate cache path and passed its cold/warm and shifted-image checks. This is not a concurrent multi-image API. In particular, the pre-existing `SETTINGS_LAYOUT` `OnceLock` is process-wide; do not reuse it for another build's layout in the same process.
- The VA scaler now returns static slices, not leaked vectors. It accepts only `75` → `eb` or `0f 85` → `90 e9`; the code address and old opcode still have to match. On this ELF, `0x0f8c2b4e` is `0f 85 8c 00 00 00`. Its replacement is `90 e9 8c 00 00 00`; both reach `0x0f8c2be0`, also the destination of the stock null-`vapostproc` branch at `0x0f8c2b6d`. The cold locator proves this edge; the existing cache validator checks the opcode form, not full semantic identity. The owner-private cache is in the trusted local boundary.

## Gates

The commands below use the final sources. Cargo ran offline. These are the verbatim result lines; per-test success lines and progress output are omitted.

`cargo test -p sleepy-quiet` — exit 0:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.81s
test result: ok. 62 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

`cargo clippy -p sleepy-quiet --all-targets -- -D warnings` — exit 0:

```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.37s
```

`cargo test --release -p phoenix-hook -p phoenix-sigs` — exit 0:

```text
    Finished `release` profile [optimized] target(s) in 0.02s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

`cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings` — exit 0:

```text
    Finished `release` profile [optimized] target(s) in 0.03s
```

`discord/desktop/source/build.sh` — exit 0. The repeated locked tests and lints return the same counts, the explicit `phoenix-2498` configuration checks, and both release builds finish:

```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.10s
    Finished `release` profile [optimized] target(s) in 0.00s
    Finished `release` profile [optimized] target(s) in 6.56s
Loader: 5ac0819322eb168569f6911e674d12b25797c6eec6589b4473b1e6688b57a032  ../native/libphoenix.so
```

An earlier attempt to redirect the build's output directory through a mount sandbox could not execute `rustc` (`Permission denied (os error 13)`). The successful run above uses the repository build script and replaces only the staged repository artifact.

`target/release/sigscan ../../build/desktop-current/root/usr/bin/discord-phoenix check` — exit 1, exactly the known five misses. The other 22 checks return `ok`; the fixture wrapper returns 0.

```text
MISS  wayland frame        Wayland frame matched 0 times
MISS  settings label       settings label loader matched 0 times
MISS  message body         message body builder matched 0 times
MISS  message context menu MessageContextMenu channel_id offset not found
MISS  native text fields   FieldState::new thunks matched 0 times
ok    va scaler            0xf8c2b4e [90, e9]
Error: 5 locators missed this build
Linux 2498 fixture: all required locators passed; five known misses.
```

`python3 -I discord/desktop/tests/test_quietctl.py` — exit 0:

```text
.............
----------------------------------------------------------------------
Ran 13 tests in 0.498s

OK
```

`python3 -I discord/desktop/tests/test_launcher.py` — exit 0:

```text
..........
----------------------------------------------------------------------
Ran 10 tests in 0.296s

OK
```

The additional file benchmark reports `locators bench: cold 442.935397ms, warm 285.015µs` and `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 62 filtered out; finished in 1.08s`. The cached RustSec audit loaded 1,597 advisories and scanned 23 locked dependencies, exit 0 with no findings. The local advisory checkout is dated 2026-12-03; no network refresh ran.

### Isolated warm start

The real ELF runs with `--help` under `bwrap` without network, display, live profile, or inherited environment. The test copies the shipped seed to a fresh cache at `0600`, as the launcher does, and supplies a font override. The final default run exits 0:

```text
[quiet INFO sleepy_quiet::cosmetic_assets] cosmetic assets: applied 12 cosmetic patch(es)
[quiet INFO sleepy_quiet] profile: cosmetic assets 922.546µs
[quiet INFO sleepy_quiet::locs] locators: 16 reused, 0 found in 2.831162ms
[quiet INFO sleepy_quiet] quiet: prepare took 4.014155ms
[quiet INFO sleepy_quiet] quiet: native hooks installed
```

The initial staged loader logged `cosmetic assets: applied 13 cosmetic patch(es)` and `locators: 16 reused, 0 found in 2.911518ms`; it did not render the profile that would take the bad jump. The final count is 12 because the unsafe banner jump is gone. The seed contains 16 unique results. The old count of 22 included three extra builder validations and three extra style validations; the new memo skips those repeats. The `sigscan` success count measures a different set of checks.

The profile opt-out run logs three asset edits (the tag literals); the run with both master settings off logs none. Both still reuse 16 seed results. A separate 2383 sandbox run logs `quiet: unsupported Phoenix build; the loader only patches 0.1.0.2498` and reaches neither the cosmetic patch loop nor the prepare completion line.

## Accepted risks and audit disposition

- **Banner and Div-id scope:** `/banners/` and the banner literals do not distinguish a guild ID from a user ID, so guild banner images can disappear too. The Div-id substring fallback can hide unrelated elements or controls if they share a matching ID; it does not prove a component's role. `/collectibles/` and video/Rive matching can also suppress other assets on those shared paths. These visual trade-offs are acceptable for this owner's declutter build with the next-launch opt-out. Narrow the matchers before claiming profile-only behavior or distributing a profile-only default more widely. There is no logged-in evidence that the earlier effect is gone.
- **Media purge:** Skips `.refs`, symlinks, and entries outside the allowed type and ownership. On a synthetic unlink failure, the good entry was removed and the marker stayed absent; a second purge removed the failed entry and created the `0600` marker. A symlink marker and its target stayed untouched. `O_EXCL | O_NOFOLLOW` closes marker replacement at creation. The purge intentionally clears more than cosmetic images, so avatars and emoji can re-download. Directory checks are not a defense against concurrent same-user changes to the data tree.
- **`glyph-asvs-audit.out`:** The old artifact mismatch is superseded by the payload comparison below. Trusted XDG parents, bounded JSON filters that pass unparseable payloads through, and exact-build unsafe FFI are existing residual risks, not new release blockers for this local deployment. The system launcher makes a private seed copy; direct loading of a root-owned seed can fall back to a scan. Android findings are out of scope.
- **`stealth-security-3.out`:** The per-entry retry, no-follow marker, and patch-comment findings are already addressed in the current sources. The missing parent-directory check was a blocker and is fixed. The banner and Div-id risks are as described above; unused imports and visibility cleanups are not blockers.
- **`stealth-size-2.out` and `stealth-size-3.out`:** The cache-scoped memo and static VA patch are in place. Keep the current seed serialization, individual write checks, and release profile. Registry deduplication, broader batching, and linker/profile changes are optional and do not justify invalidating the seed or weakening validation.
- **Documentation:** The install commands now identify `-5`, and the active artifact numbers match the files. The dated port note and task history point to this report. Your changelog has one entry per new fix under `Fixed`, plus the package update under `Changed`; `Unreleased` remains appropriate for work not published here. The desktop skill still contains a superseded 2334 baseline and install example, and its internals note incorrectly says the seed predates 2498. The skill files are unchanged because the edit was not permitted; use the current desktop guide instead.

## Final artifacts

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `discord/desktop/native/libphoenix.so` (stripped Linux x86_64) | 1,206,344 | `5ac0819322eb168569f6911e674d12b25797c6eec6589b4473b1e6688b57a032` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2498-5-x86_64.pkg.tar.zst` | 365,017,340 | `b6f64e8814216f7714664ceac739790c8e0bcce198149e4b9ddaf570b4c32334` |
| `discord/desktop/native/quiet-locators.json` (unchanged) | 22,104 | `6a611823ee3e4dd7fcfccb3f156daef90a7f5079978e0a09083814be092e0787` |
| Staged Phoenix 2498 executable (unchanged) | 467,412,408 | `92f52aaf124a8708d3acd5cd288b2616997b01e168de6356a9649c2996b12e4a` |

The seed key is `21:2498:3b0ee7f20d848c80:467412408:7171117527284592882`. The package build exits 0 and `.PKGINFO` reports `pkgver = 0.1.0.2498-5` and `arch = x86_64`. Byte comparison verifies the packaged loader, seed, Python helper, executable, and system-path launcher. Before this review the staged loader was `64f52d1f22cd6877ca5f3a5b895b271b320cd7e734c9d33981fe5f599ed8ab29` (1,205,904 bytes). The unchanged `-4` archive is `1da94240daf1f4ae7d1afd0df72514c01ca36466d3b6b2252ac799e82a4598d8` (365,016,425 bytes); it contains loader `03aa1d65bea63cd9e685550b7fa5c67f4698141a98227d596b59b071b14b77f4` (1,205,304 bytes).

Changed implementation and test files: `cosmetic_assets.rs`, `settings.rs`, `quietctl.py`, `test_quietctl.py`, and `PKGBUILD`. Updated the staged loader, added the `-5` archive, and updated `README.md`, `CLAUDE.md`, `AGENTS.md`, `TASKS.md`, `TODO.md`, `discord/README.md`, `discord/desktop/README.md`, `discord/CHANGELOG.md`, the dated 2498 port note, and this report. No install, publication, restart, shutdown, webhook action, or Android change was performed.

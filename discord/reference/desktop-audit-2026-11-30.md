# Desktop loader audit — November 30, 2026

> Historical. The final pass is in
> [desktop-audit-2026-11-30-final.md](desktop-audit-2026-11-30-final.md).


## Scope

This pass covers the Linux x86-64 loader, all four workspace crates, the
launcher, the installer, and the settings CLI. It compares the shipped
Phoenix 0.1.0.2334 image (ELF build ID
`cbe4ba16fbcb47d4653b5a666f7dd6f65bfccbb825`) with the source, checks the
package, and exercises startup in a fresh profile with no network or display.
It does not inspect live payloads, prove Discord's private Rust ABI, or assess
Discord's authentication, server, or media security.

## Server and clan tags

The running client was already using the installed `2e2c7758…` loader before
this pass. Its settings leave the tag filter on, and the previous cache marker
exists. An old loader mapping does not explain the report.

- **Gateway.** The recursive walk used to stop after 12 levels, and the
  prefilter missed escaped key names. The revised walk uses the JSON decoder's
  nesting limit. It keeps `primary_guild: null` instead of omitting the field,
  so an update that distinguishes absence from null can clear an old tag.
  Only message and channel-order filters still need an event-name check.
- **HTTP.** The previous hook watched only `GET` on selected path prefixes.
  It now also watches message search and selected write responses that return
  messages. The packed executable contains `/users/@me/messages/search/tabs`.
  The friend and DM user objects also arrive from `/relationships` and
  `/private-channels`, which the old list did not watch; both routes are now
  tracked. Responses to other writes and streaming bodies still pass through,
  and the response bound is 64 MiB. The tracker keeps a path without its
  query, registers only after poll installation succeeds, and clears a
  cancelled request's record if its future address is reused.
- **Gateway bound.** Guild and member snapshots over 16 MiB bypassed the
  filter and repopulated tags. The bound is now 64 MiB; an oversized payload
  logs its event name and size before it is forwarded.
- **Settings and cache.** **Server tags** controls the layout, gateway, HTTP,
  and cache layers. Older `clanTags` values still work when `serverTags` is
  absent. The launcher migrates each existing cache separately, writes a
  `.server-tags-v3` marker after a successful transaction, and preserves
  TEXT and BLOB storage types. A new profile has its own marker. Oversized,
  non-JSON, and otherwise unrecognized rows are not rewritten.

On November 30, a read-only copy of the live profile cache held 1,171
non-null `primary_guild` objects and 16 `GUILD_TAGS` features; running the
migration on that copy cleared both to zero. After the client exited, the
installed launcher migration ran on the live cache: all structural tag counts
reached zero, the `.server-tags-v3` marker is mode `0600`, and SQLite
`quick_check` is `ok`. The migration does not edit ordinary message text that
happens to mention a tag field name.

The client then started with the older loader and repopulated 801 user and 73
message tag rows through the unwatched relationship routes. The marker was
removed so the next clean start reruns the migration; the new loader also
watches those routes, so they should not repopulate.

A later logged-in run still showed the badges. A fresh cache, a clean
`.server-tags-v3` migration, and the new loader all left 800+ user rows with
`primary_guild` after login. The `/users` responses are the stream body
variant (tag 1) and their chunks are compressed; the full-body response
filter never runs. Forcing identity encodings and renaming the key inside the
streamed chunks still left old-key rows. Dropping every gateway payload the
filter would replace also left them. A field-table rename changed
serialization but not deserialization. The stable `f40f8a0d` build is
restored. The next fix has to decode and filter the HTTP body stream or patch
the user model's deserialization; do not claim the tags are fixed.

These cases have synthetic regression coverage. The logged-in render of the
reported tag is not verified. If you still see a tag after a full restart,
note whether it's in a message, a profile, the member list, or a DM header.
Do not include a screenshot or message content.

## Size and unused code

- Removed the unused Android ShadowHook backend, its no-op offline feature,
  its git dependency, and the obsolete Phoenix 2233 Sentry helper. The active
  native transport and crash suppression remain.
- Removed unused modal and full GPUI layout locators. Keep the offline
  ELF, PE, and Mach-O parsers and the reports `sigscan` actually uses.
- Removed ineffective debug logging, three overlapping gateway routing
  lists, an unchanged HTTP status write, and the settings callback's
  per-render action registry. The loader now inspects only the main
  executable, not every mapped library.
- Keep the current Rust optimization profile. A full `z` build caused a
  warm-start regression (17 ms); abort-on-panic would remove filter recovery.
  The Intel formatter still serves live locator predicates. A typed decoder
  migration is a separate change and needs parity tests. The final stripped
  loader is 1,277,384 bytes, 25,624 bytes (2%) below the previous build.

## System package

The `discord-phoenix 0.1.0.2334-2` package installs the extracted tree at
`/opt/discord-phoenix`, the launcher at `/usr/bin/discord-phoenix`, and the
loader and seed under `/usr/lib/discord-phoenix`. The installed app binary is
`9266d886…`, matching the build tree. A root-owned package seed cannot satisfy
the loader's owner check, so the launcher copies it into the user cache with
mode `0600` before the first start. A hidden `com.discord.libdiscord.desktop`
entry keeps an existing dock favorite on the launcher instead of the bare app
binary. The launcher waits for an exiting client only when a profile lacks the
`.server-tags-v3` marker; a run with a client present measured 31 ms with the
marker and 5.0 s while migration was pending. An isolated `--help` start from
the installed launcher reused 27 locator hits and installed the gateway, HTTP,
GPUI and count hooks. The loader is `f40f8a0d…` (1,277,384 bytes) and 58
loader tests pass.

## Unsafe boundaries

| Area | Why unsafe remains | Checked in this pass |
| --- | --- | --- |
| ELF images, patch writes, and trampolines | The loader reads live ELF mappings and modifies the host's code and tables. | The raw live-byte constructor is private. Notes must fit in readable load segments. Entry patches must fit a live executable function. The patch lock covers the permission snapshot, word merge, write, and restore; a restore error says whether a patch landed. Trampolines are filled RW, sealed RX, and published before the entry jump. |
| Gateway and pending counts | Host callbacks use private layouts and result buffers. | Registry records are rechecked against their name bytes and handler addresses. The gateway tail is opaque `MaybeUninit` storage. Filter panic recovery calls the original handler only once. Count locators and their hook preflights pass for this build. |
| HTTP transport | Request, poll, allocator, and byte-buffer contracts cross the host ABI. | Unknown method tags do not read an extension payload. Reads are bounded and tag-directed. The status is no longer rewritten. The response replacement is built before the old body is dropped. |
| GPUI and settings | The host supplies live Divs, styles, strings, and builder functions. | Settings scratch buffers and result storage admit uninitialized fields. Switch field widths and overlap are checked against scratch capacity. Shared-string fields use unaligned reads. The unverified Experiments store mutation is removed. |
| File and process interposers | libc passes file and process arguments across the C ABI. | Only the claimed executable enables the hooks. Config and locator reads reject symlinks and non-regular files without blocking on a FIFO. Installed files are replaced by rename. |

The review does **not** certify all unsafe paths. In particular, the custom
HTTP `Bytes` vtable still cannot supply the host's `BytesMut` conversion;
that slot aborts if the host calls it. The existing open interposers also
model variadic libc functions with fixed-arity Rust entry points. Native
callbacks rely on the located SysV layouts, startup quiescence, and host
borrow lifetimes. A host panic crossing a non-unwinding C-ABI detour can abort.
Cache checks reduce bad addresses and overlaps but do not independently derive
every cached offset. The direct Switch description write is still not a host
setter. Keep these limitations explicit when you change the target build.

The offline scanner also has follow-ups: limit aggregate allocation and packed
relocation deltas in `file.rs`, check overlapping pattern matches, and avoid
sharing a reference index between different same-shaped images. Those do not
run on the normal client path in this form; don't feed the offline tool
untrusted binaries outside an isolated environment.

## OWASP and documentation style

Use the [OWASP Top 10:2025](https://owasp.org/Top10/2025/) and the applicable
parts of [OWASP ASVS 5.0](https://asvs.owasp.org/) as review guides, not a
compliance claim for a local preload library.

| Focus | Result |
| --- | --- |
| A01/A02: access and configuration | The installer checks owned, non-writable-by-others directories; settings and cached addresses have rules for file type, owner, size, and mode. An invalid native settings file is not overwritten by a toggle. |
| A03/A08: dependencies and integrity | The build uses `--locked`. The runtime no longer has a git dependency. The public RustSec database at `05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc` lists one advisory for a locked crate, `RUSTSEC-2021-0068`; `iced-x86` 1.22.0 satisfies its patched range (`> 1.10.3`). This is a lockfile comparison, not a scan of the closed-source app or OS. Install only a trusted extracted release; the installer does not authenticate it. |
| A05/A06: input handling and design | API URLs require an exact HTTPS authority. JSON sizes and nesting are bounded. The mod adds no listener, webview, JavaScript runtime, or persistent second host. The launcher shares the settings CLI's parser. |
| A09/A10: logs and exceptional conditions | Request paths, queries, and headers aren't logged by the loader's HTTP filters. Unreadable settings, unsupported body shapes, and unknown locator results don't trigger guessed writes. The launcher still uses process detection before maintenance; concurrently starting another client outside the launcher cannot be ruled out. |
| A04/A07: cryptography and authentication | Discord owns the session and its secrets. These are outside this audit. |

The active guides and changelog follow the project's [Google documentation
style rules](google-style.md): sentence-case headings, reader-facing
instructions, bold UI names, and one line per changelog entry. The
[November 29 OWASP audit](desktop-owasp-2026-11-29.md) is historical.

## Sunbird upstream

On November 30, [Sunbird `main` at `d1928b3`](https://github.com/sunbird-tools/sunbird/commit/d1928b3deaff14c300fa2d1b03943ac43b649abf)
was [32 commits ahead of `ebfc8b1`](https://github.com/sunbird-tools/sunbird/compare/ebfc8b1be8fb7be2b9ed52e3a7064513831e0360...d1928b3deaff14c300fa2d1b03943ac43b649abf),
with 32 open PRs. No upstream code was run or ported.

- [PR #275](https://github.com/sunbird-tools/sunbird/pull/275) distinguishes a
  hook not yet exercised after login from a hook that has failed. Treat the
  isolated starts here the same way: they check installation, not rendering.
- [PR #277](https://github.com/sunbird-tools/sunbird/pull/277) installs a
  restore guard before temporary draw writes. Borrow its rollback test
  pattern, not the renderer.
- [PR #262](https://github.com/sunbird-tools/sunbird/pull/262) bounds cache
  entries and work per drain. Test existing bounds without adding a worker.
- Open PRs [#267](https://github.com/sunbird-tools/sunbird/pull/267),
  [#273](https://github.com/sunbird-tools/sunbird/pull/273), and
  [#272](https://github.com/sunbird-tools/sunbird/pull/272) cover rich presence,
  call layout, and Linux launcher metadata. The installed desktop entry
  already supplies `StartupWMClass`; none resolves the reported tag.

## Verification

The final loader is 1,277,384 bytes (SHA-256 `f40f8a0d…`) and its seed is
22,642 bytes (`388a4e11…`). The loader tests (58), release hook and signature
tests (6 and 7), Clippy, `sigscan check` (exactly the five known misses),
synthetic launcher and migration tests (3), relationship and private-channel
response tests, launcher timing (31 ms with the marker versus 5.0 s while
pending), and isolated starts (warm prepare median 3.38 ms over 7 runs, versus
3.63 ms for the previous loader) are recorded on the
[task board](../../TASKS.md#validation). The system package
`discord-phoenix 0.1.0.2334-2` is registered with pacman and its app binary
matches the build tree. The loader and launcher were installed by atomic
rename; the running client still maps the previous loader inode. No live
Discord restart was performed.

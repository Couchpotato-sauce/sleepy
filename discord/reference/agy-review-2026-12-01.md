# AGY model inventory and review — 2026-12-01

## Inventory without model calls

`agy models` and the ACP `--inventory` path list the models without a prompt.
The ACP session also exposes `thought_level` (low, medium, high, xhigh) and
`mode` (default, accept-edits, auto, plan).

| Family | Variants |
| --- | --- |
| Gemini 4 Neon | Low, Medium, High, XHigh |
| Gemini 4 Carbon | Low, Medium, High |
| Gemini 4 Hydrogen | Low, Medium, High, XHigh |
| Orchestrator | Neon, Carbon, Argon |
| Claude Opus 5.5 | Low, Medium, High |
| Claude Sonnet 5.5 | Low, Medium, High |

The benchmark charts also show Claude Fable 5.2 and GPT-6.2, but AGY does not
offer them. The available top-value choices are Claude Opus 5.5 (High) and
Gemini 4 Hydrogen (XHigh); Sonnet 5.5 (High) is the cheaper fallback.

`agy-acp.py` gained `--model`, `--effort`, `--config ID=VALUE` and
`--inventory`. The inventory path creates a session and prints its config
options without calling a model. A token-free test confirmed that
`model=claude-opus-5-5` and `thought_level=high` are applied to the session.

## Review

- **Claude Opus 5.5 (High)** reviewed the new `Div::id(ElementId)` hook. The
  first run was blocked by the driver's default deny for shell tools after
  about 19.6k tokens; the rerun used a disposable source copy and
  `--auto-approve`, so it could run read-only `sed`, `objdump` and `readelf`.
- **Gemini 4 Hydrogen (XHigh)** was asked for a broad workspace audit. Its
  first run could not read the workspace files; the rerun used the disposable
  copy. It reported the in-flight response race, the launcher loader checks,
  the stale Android patch targets and several lower-priority cleanups. The
  applied fixes and remaining items are in the
  [December 1 audit](desktop-audit-2026-12-01.md#follow-up-review).

## Findings and fixes

| Finding | Severity | Resolution |
| --- | --- | --- |
| The `IMAGE` static pointed at the stack-local `Image` descriptor after `prepare` returned. | Critical | The descriptor is leaked for the process lifetime; the mapped segments are the process executable and already live. |
| `ElementId` is a 0x28-byte enum, not `(pointer, length)`: byte 0 is the discriminant, `Name` (2) has a SmolStr at `+8`, `NamedInteger` (5) has a u64 at `+8` and the SmolStr at `+0x10`. | Critical | The decoder now reads the discriminant, tag, pointer and length at the measured offsets. A unit test covers both variants. |
| Unnamed variants lost the emoji font exemption because `quick` was never set. | High | Only named ids are classified and styled; unnamed ElementId Divs are left untouched. |
| Reading through `Image::read` could alias writable `.data`, `.bss` or `.got`. | Medium | Names are accepted only from non-writable, non-executable segments. |
| A panic across the `extern "C"` detour aborts the process. | Low | Same known class as the existing hooks; the original would already have panicked. |
| The seed carried `locs::VERSION` 12 after the source moved to 13. | Low | The version is bumped and the regenerated seed key is `13:…`. The package seed is root-owned and copied into the user cache by the launcher. |
| No test covered the ElementId decode. | Info | `divhide::tests::decodes_static_element_ids` builds both variants and checks the writable-segment rejection. |

The Opus review was run against a copy taken before the image-descriptor fix;
the fix was already in the working tree when the report arrived. The layout,
rodata and font findings were applied after it.

## Second round: storage, boosts and the quota

Later on December 1, three Gemini agents ran against disposable copies of the
workspace.

- **Gemini 4 Neon, storage.** It traced the `device_prefs.json` churn to
  `LAST_CLIENT_HEARTBEAT_SESSION` and produced the
  [storage plan](desktop-storage-2026-12-01.md): the heartbeat saver at vtable
  `0x1aa4ded0 + 0x18` queues a dirty operation, and the 500 ms debounce rewrites
  the whole file. The plan lists a full-suppression patch (A1), a one-byte
  caller patch (A2) and a 15-minute throttle (B). The loader implements A1;
  the user-setting callers and the logout clear are untouched.
- **Gemini 4 Neon, Server Boosts.** It confirmed the `GuildBoostGoal` selector
  gate: a `None` result omits the sidebar row, and the row is what dispatches
  the Guild Powerups card builder. It also found why the ElementId hook alone
  failed: the card builder calls `.flex()` after `Div::id(ElementId)`, and that
  writes `StyleRefinement.display = 1` again at `+0x277`. The loader now
  forces the selector's own `None` path; the row skip and label blank stay as
  fallbacks.
- **Gemini 4 Hydrogen, broad audit.** Two runs reached the 30- and 45-minute
  cutoffs without a written report, and the second ended on the AGY individual
  quota (reset about four hours later). Its transcript shows the first run had
  reached the hardcoded Sentry DSN and the early telemetry initialisation when
  the cutoff hit. That finding needs no change: `sentry.io` is in
  `BLOCKED_HOSTS`, and the matcher accepts subdomains, so the ingest host is
  dropped before the request leaves. Its memory exploration produced no
  conclusion. The earlier Hydrogen pass in this note and the
  [December 1 audit](desktop-audit-2026-12-01.md) still cover the unused-code,
  unsafe, OWASP, style and memory categories. Rerun the broad audit after the
  quota resets if you want a fresh pass over the new `prefs.rs` and selector
  patch.

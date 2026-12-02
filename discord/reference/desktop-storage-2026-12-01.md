# Desktop storage audit — AGY Gemini 4 Neon plan, December 1

The plan below is the AGY read-only analysis of the `device_prefs.json`
heartbeat and the other background writers. The loader implements Option A1
in `crates/sleepy-quiet/src/prefs.rs`: force the dedicated saver onto its
stock `Weak::upgrade` early return, so the dirty queue stays empty. Option B
(the 15-minute throttle) is not applied. The SQLite store stays on disk;
its writes are user data, not a heartbeat.

---

# Stop Constant Storage Writes During Voice Calls (Phoenix 0.1.0.2334)

> [!NOTE]
> **Read-only static analysis only.** The Discord binary was never executed, no workspace files were modified, and **no live verification has been performed**. All addresses, instruction bytes, and call paths below were extracted statically from [`discord-phoenix`](file:///tmp/agy-work/desktop-storage/bin/discord-phoenix) (ELF64 x86_64 PIE, GNU Build ID `cbe4ba16fbcb47d4653b5a666f7dd6f65bcbb825`, entry `0x9648000`) using [`sigscan`](file:///tmp/agy-work/desktop-storage/bin/sigscan), `objdump`, and `readelf`. Where runtime behavior cannot be determined statically, it is explicitly flagged.

---

## Goal

Eliminate Discord Phoenix's continuous disk writes to `device_prefs.json` (~12.4 KiB rewritten with two `fsync` calls every ~1–6 seconds during voice calls; ~56 KiB/min observed in docs) caused by `LAST_CLIENT_HEARTBEAT_SESSION` timestamp updates, while guaranteeing that real user settings continue to persist normally and login/voice sessions stay reliable. In parallel, audit all other background disk writers (`perf-run.json`, crash queue, logs, SQLite cache WAL/SHM, and locks) and document safe suppression options.

---

## User Review Required

Before implementing any code changes, please confirm the design choices below:

1. **Heartbeat persistence strategy (Task 2)**:
   - **Option A1 (Recommended — Full Suppression at setter `0x17df0cb1`)**: Zero `device_prefs.json` writes from `LAST_CLIENT_HEARTBEAT_SESSION` during the process lifetime. Keeps the in-memory `HeartbeatSession` (UUID + `lastUsedTimestamp` + 30-min rotation) completely live and keeps the logout clear path intact. Only difference: restarting Discord within 30 minutes generates a fresh analytics UUID instead of reusing the prior process's UUID.
   - **Option A2 (Alternative — 1-Byte Suppression at sole caller `0x98a8f32`)**: Same behavior as A1, patches 1 byte (`74 -> eb`) at the single call site instead of 2 bytes (`0f 84 -> 90 e9`) inside the setter. Slightly less self-anchored to the string literal than A1.
   - **Option B (Coalescing at throttle `0x98a9329`)**: Changes the hardcoded `1,000 ms` (`0x3e8`) persist throttle to `900,000 ms` (`15 min`, `0x000dbba0`) or `1,800,000 ms` (`30 min`, `0x001b7740`). Reduces writes by ~68x–900x (~0.8 KiB/min) while still preserving cross-restart 30-minute session UUID continuity.
2. **Activation knob**:
   - **Recommended**: Always on by default with an environment opt-out `SLEEPY_NO_HEARTBEAT_SUPPRESS=1` (matches [`expiry.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/expiry.rs#L14-L17) and `va_scaler` — no `quiet.json` schema churn since startup code patches cannot toggle live).
   - **Alternative**: Gate on existing `config::get().notrack.disable_analytics` (or add a flat `quiet.json` key in both [`config.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/config.rs) and [`quietctl.py`](file:///tmp/agy-work/desktop-storage/bin/quietctl.py)).
3. **Optional companion disk-write reductions (Task 3)**:
   - **SQLite `store/*/cache.sqlite` WAL/SHM**: In build 2334, `store/` is disk-backed (Nov 28 baseline showed ~14 MB/min WAL+SHM churn, though build-2334 call-time volume is not statically determinable). Should we leave `store/` on disk (saving ~37 MiB RAM) or add an opt-in launcher mode (e.g., `SLEEPY_TMPFS_STORE=1`) or widen `wal_autocheckpoint`?
   - **`perf-run.json` syscall cleanup**: [`logfile.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/logfile.rs#L32) already drops all writes to `/dev/null`, so zero bytes hit disk. Should we leave it as-is or also short-circuit `0x97d8612` to avoid the ~60s `open64`/`write`/`rename(ENOENT)` syscalls?

---

## Task (1): Exact Call Path & Separation from User Settings

### 1.1 Data Model (`HeartbeatSession`)

The persisted value under key `"LAST_CLIENT_HEARTBEAT_SESSION"` (`0x295aaea`, len `0x1d`) is a 48-byte (`0x30`) Copy struct serialized by `0x17572740` (from `0x17df0ca0`) and deserialized by `0x173c1160` -> visitor `0x1764a3a0` (GOT `0x1afc5db0`, sole caller `0x173c11af`):

| Struct Offset | JSON Field | Rodata VA (len) | Semantics |
| --- | --- | --- | --- |
| `+0x00..+0x10` | `"userId"` (optional) | `0x498c7c1` (6) | Optional user snowflake (`tag == 2` means absent/none) |
| `+0x10..+0x20` | `"uuid"` | `0x29257d8` (4) | 128-bit UUID (`client_heartbeat_session_id`) |
| `+0x20..+0x28` | `"createdAtTimestamp"` | `0x5b7a9f2` (18) | Epoch milliseconds when UUID was created |
| `+0x28..+0x30` | `"lastUsedTimestamp"` | `0x5b7aa04` (17) | Epoch milliseconds updated on every analytics/heartbeat touch |
| *(constant)* | `"version"` | `0x2959b81` (7) | Hardcoded `1` (`movl $1, 0x78(%rsp)` at `0x17df0d4d`) |

### 1.2 Startup Initialization (Once per Process)

1. `0x97be79c + 0xbe38` (`0x97ca5d4`) calls `0x988de90` (GOT `0x1ae753b8`).
2. `0x988de90` calls getter **`0x988dfa0`**, which reads `"LAST_CLIENT_HEARTBEAT_SESSION"` from `DevicePrefsStore` (`[rbx+0x6e0]+0x10`) via `0x9814540` and deserializes it via `0x173c1160` -> `0x1764a3a0`.
3. `0x988de90` initializes `AnalyticsClient` (`[rbx+0x80]`) via `0x98920df` (reusing the persisted session if `userId` matches and `now_ms - lastUsedTimestamp <= 0x1b773f` = `1,799,999 ms` ≈ 30 min), and copies the UUID into SuperProperties (`[rbx+0x690]`) via `0x9892879` + `0x9892d1a`.
4. `0x988de90` installs a `Weak<Runtime>` trait object with vtable **`0x1aa4ded0`** into `[analytics + 0x4a8 / 0x4b0]` via `0x98938d7` (verified via `.rela.dyn` `R_X86_64_RELATIVE` addends):
   - `+0x00`: `0x1743b3c0` (`drop_in_place`)
   - `+0x08`: `0x8` (size)
   - `+0x10`: `0x8` (align)
   - `+0x18`: **`0x17df0ca0`** (`save(&Weak<Runtime>, &HeartbeatSession)`)
   - `+0x20`: **`0x17df0f10`** (`clear(&Weak<Runtime>, u128_uuid)`)

### 1.3 Constant Runtime Save Path (During Voice Calls)

```mermaid
flowchart TD
    T1["AnalyticsClient::track_event 0x98a7bab (1,396 callers via GOT 0x1ace4578)"] --> T1b["0x98a8c46 (runs before HTTP notrack filter)"]
    T2["client_heartbeat async loop 0x177a6160 -> 0x177a6ae6 -> 0x17a5d3e0"] --> T2b["0x19660ce9 (GOT 0x1afd13a0)"]
    T1b --> CONV["0x98a8eb1 (locks +0x4a0 and +0x448)"]
    T2b --> CONV
    CONV --> TOUCH["0x98a924a (updates lastUsedTimestamp; dirty=1 if elapsed >= 0x3e8 = 1,000 ms at 0x98a9327)"]
    TOUCH -->|"dirty == 1 (0x98a8f32 je 0x98a8f67)"| VCALL["0x98a8f64 call qword ptr [rcx+0x18] (sole caller)"]
    VCALL --> SETTER["0x17df0ca0 (vtable 0x1aa4ded0+0x18, upgrades Weak)"]
    SETTER --> SER["0x17572740 (JSON serialize HeartbeatSession)"]
    SER --> UPD["0x17361650 (single caller 0x17df0e20: updates HashMap + pushes 40B DirtyOp to Vec)"]
    UPD -->|"0x17ceb9c0 == true (skips UI broadcast)"| SCHED["0x17a5e320 schedule_device_prefs_save (shared with ~86 user-setting callers)"]
    USER["~86 user-setting setters (e.g. 0x17a5dcb0, 0x171ae*, 0x172cd*..0x172cf*)"] --> SCHED
    SCHED -->|"500 ms timer 0x1dcd6500 ns"| POLL["0x177d6e70 -> 0x173cc140 -> 0x17886fc0 -> 0x17d8a1a0"]
    POLL --> FLUSH["0x17b888d0 DevicePrefsStore::flush_to_disk"]
    FLUSH --> IO["flock device_prefs.json.lock -> read -> merge -> write 12.4 KiB .tmp -> fsync #1 -> rename -> dir fsync #2"]
```

Key verified facts in this chain:
- **Why writes happen constantly during voice calls even with `notrack` enabled**:
  - `0x98a7bab` (`AnalyticsClient::track_event`, **1,396 callers** across voice/media/UI telemetry) updates the heartbeat session *before* events are queued for HTTP `/science` (where Sleepy's HTTP `notrack` filter drops them). Even if Discord's own opt-out flag `[rdi+0x60d]` is set, `0x98a2542` still permits 5 allowlisted events (`0x1ac50090`: `session_start_client`, `ready_payload_received`, `gateway_connected`, `app_opened`, `app_background`).
  - Separately, the `client_heartbeat` async task (`0x177a6160` -> `0x17a5d3e0` -> `0x19660ce9`) calls `0x98a8eb1` directly with `create_if_missing = 1`, bypassing `0x98a2542`.
- **The 1-second persist throttle (`0x98a924a`)**:
  - At `0x98a9314`, `lastUsedTimestamp` (`[rbx+0x48]`) is always updated in memory.
  - At `0x98a9318..0x98a934a`, `dirty` (`dl = 1`) is set whenever `last_persisted_ts` is `None`, a new session was generated (`>= 30 min` idle at `0x98a9291`), the clock went backwards, or `now_ms - last_persisted_ts >= 0x3e8` (**1,000 ms** at `0x98a9327`).
- **Full-file rewrite with double `fsync` (`0x17b888d0`)**:
  - `0x17a5e320` coalesces saves with an `AtomicBool` (`[arc+0x110]`) and a **500 ms** (`0x1dcd6500` ns at `0x17a5e376`) timer.
  - `0x17b888d0` drains `Vec<DirtyOp>` (`[r15+0x58]`); if empty (`rbx == 0`), it returns immediately without touching disk. Otherwise it opens and `flock`s `device_prefs.json.lock` (`0x17c88780`), reads `device_prefs.json` (`0x973e790`), merges ops (`0x173baca0`), stamps `libdiscord.device_prefs.version` (`0x17c867b0`), serializes the entire ~12.4 KiB JSON (`0x173c6e50`), writes `device_prefs.json.tmp` (`0x97786b0`), calls **`fsync` #1** (`0x97b03e0` -> `fsync@GOT 0x1affaca0`), closes fd, `rename`s `.tmp` -> `device_prefs.json` (`0x97b04e0`), and opens the parent directory for **`fsync` #2** (`0x17c88440` -> `0x97b03e0`).
  - Note: A ~12.4 KiB file rewritten ~4.5 times/min produces ~56 KiB/min (matches the documented measurement); the exact call-time event cadence on build 2334 is runtime-dependent and not statically determinable.

### 1.4 Complete Separation: Heartbeat Writes vs. User Settings & Other `device_prefs` Functions

**All 12 RIP-relative `lea` references to `"LAST_CLIENT_HEARTBEAT_SESSION"` (`0x295aaea`) accounted for:**

| Count | Addresses | Role |
| --- | --- | --- |
| 1 | `0x988dfa0` | Startup getter (reads from `[rbx+0x6e0]+0x10` once) |
| 2 | `0x17df0e0c`, `0x17df0e2e` (in `0x17df0ca0`) | Dedicated heartbeat setter (`vtable+0x18`, calls `0x17361650` then `0x17a5e320`) |
| 2 | `0x17df0f54`, `0x17df0f76` (in `0x17df0f10`) | Dedicated heartbeat clearer (`vtable+0x20`, calls `0x17361d50`; invoked only from `0x1965e70b` on login/logout/account switch via 6 callers) |
| 7 | `0x9ae80c4` + 6 inlined generic `set_device_pref` wrappers (`0xc7e6405`, `0x1655bccb`, `0x16d4e969`, `0x16d9e3dd`, `0x16fda7b8`, `0x17179fe4`) | Internal non-UI key filter (matching `0x17ceb9c0` SIMD check) that skips UI/window broadcast for 6 internal keys: `LAST_CLIENT_HEARTBEAT_SESSION`, `libdiscord.http_cookies`, `libdiscord.jank_per_screen_launch_arms`, `libdiscord.apex_tracked_exposures_signed_out`, `libdiscord.apex_assignments_valid`, `libdiscord.conjure.publish_eval_cooldown` |

**User settings isolation:**
- `0x17df0ca0`, `0x17361650` (single caller `0x17df0e20`), `0x98a8eb1`, and `0x98a924a` handle **exclusively** `LAST_CLIENT_HEARTBEAT_SESSION`.
- Real user settings (audio/video devices, keybinds, appearance, notifications, privacy prefs, etc.) enter `DevicePrefsStore` through the **~86 other callers** of `0x17a5e320` (e.g., `0x17a5dcb0`, `0x171ae*`, `0x172cd*..0x172cf*`, `0x16bad*`, `0x170de*`) and `libdiscord.voice.device_frecency` (`0x1621a7d0`/`0x16369ff0`, written on device use/call start, not continuously). None of them pass through `0x98a8eb1`, `0x98a924a`, `0x17df0ca0`, or `0x17361650`.

**All 4 additional `device_prefs` functions noted in the prompt (plus `Drop`):**

| Function | Role (Verified Statically) | Constant Writer During Calls? |
| --- | --- | --- |
| `0x97d1540` | `DevicePrefsStore::open_or_get(data_dir)` — looks up or opens store in global `BTreeMap` (`0x1b6db970/78/80`) | No (startup/init/migration) |
| `0x973d430` | `flush_device_prefs_for_dir(data_dir)` — synchronous flush calling `0x17b888d0` | No (shutdown/lifecycle; no-op if `Vec<DirtyOp>` is empty) |
| `0x17c86c10` | One-time startup app-group container migration/merge (sole caller `0x973ccad`, log `"app group container: could not merge device prefs"`) | No |
| `0x17c90900` | Lockfile existence/liveness probe (`app.lock`, `accounts/*/instance.lock`, `logs/discord-desktop.lock`, `device_prefs.json.lock`) | No (not a writer) |
| `0x9744d30` | `DevicePrefsStore::drop` — calls `0x17b888d0` if `dirty_ops.len() != 0` (`[rdi+0x68]`) | No (process exit only) |

> [!WARNING]
> **Why you must NOT skip only `call 0x17a5e320` inside `0x17df0ca0`:** `0x17361650` still pushes a 40-byte `DirtyOp` (plus heap-allocated `String` key/value) onto `Vec<DirtyOp>` (`[store+0x58]`) on every heartbeat tick. Skipping only `0x17a5e320` would leak memory continuously during long calls and then dump every queued op on the next real user setting save or shutdown. Both options below avoid calling `0x17361650` when suppressed/throttled, so `Vec<DirtyOp>` stays completely clean.

---

## Task (2): Minimal Build-2334 Patch & Rust Locator Sketch

All addresses below are RVAs verified against Build ID `cbe4ba16fbcb47d4653b5a666f7dd6f65bcbb825` (`LINUX_2334_BUILD_ID` in [`desktop.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sigs/src/desktop.rs#L47-L50)) and `.eh_frame_hdr` FDE bounds via `sigscan dis`.

### 2.1 Verified Exact Bytes Comparison

| Option | Function Bounds (`.eh_frame`) | Patch RVA | Original Bytes | Patched Bytes | Effect |
| --- | --- | --- | --- | --- | --- |
| **A1 (Recommended — Full Suppression at Setter)** | `0x17df_0ca0 .. 0x17df_0f06` (614 B) | `0x17df_0cb1` | `0f 84` (of `0f 84 02 01 00 00`, `je 0x17df0db9`) | **`90 e9`** (`nop; jmp 0x17df0db9`, preserves `02 01 00 00`) | Takes stock `Weak::upgrade == None` early epilogue (`0x17df0db9: add rsp, 0x88; pop rbx; pop r14; ret`). Zero heartbeat disk writes, zero JSON allocs, zero `DirtyOp` growth. Self-anchored to `"LAST_CLIENT_HEARTBEAT_SESSION"` at `0x17df0e0c`. |
| **A2 (Alternative — 1-Byte Suppression at Call Site)** | `0x098a_8eb1 .. 0x098a_8fa7` (246 B) | `0x098a_8f32` | `74` (of `74 33`, `je short 0x98a8f67`) | **`eb`** (`jmp short 0x98a8f67`, preserves `33`) | Skips `[r15+0x4b0]+0x18` indirect call and jumps directly to mutex unlock (`0x98a8f67: mov rdi, rbx; call 0x977f1b6`). Same zero-write effect as A1, 1 byte, skips even the ~1 Hz vtable call. |
| **B (Coalescing — 15-Min Throttle)** | `0x098a_924a .. 0x098a_9362` (280 B) | `0x098a_9329` | `e8 03 00 00` (`imm32` of `48 3d e8 03 00 00`, `cmp rax, 1000`) | **`a0 bb 0d 00`** (`900,000 ms` = 15 min; or `40 77 1b 00` = 30 min) | Writes once on session creation, then at most once every 15 min (~0.8 KiB/min). Preserves cross-restart 30-min UUID continuity. Safe from `i32` sign-extension in `REX.W 3D id` for any value `<= 0x7fff_ffff`. |

*(Option C — NOPing `0x17361898` `74 68` inside `0x17361650` to update the in-memory `DevicePrefsStore` map without pushing `DirtyOp` — is strictly inferior because nothing reads `LAST_CLIENT_HEARTBEAT_SESSION` from `DevicePrefsStore` after startup `0x988dfa0`, while Option C still runs `serde_json` serialization and takes the store mutex.)*

**Exact disassembly verification at Option A1 (`0x17df0ca0`):**
```asm
17df0ca0: 41 56                    push   %r14
17df0ca2: 53                       push   %rbx
17df0ca3: 48 81 ec 88 00 00 00     sub    $0x88,%rsp
17df0caa: 4c 8b 37                 mov    (%rdi),%r14             ; check[0..3]
17df0cad: 49 83 fe ff              cmp    $0xffffffffffffffff,%r14 ; check[3..7]
17df0cb1: 0f 84 02 01 00 00        je     17df0db9                ; PATCH: 0f 84 -> 90 e9 (nop; jmp 17df0db9)
...
17df0db9: 48 81 c4 88 00 00 00     add    $0x88,%rsp              ; destination (11 bytes verified)
17df0dc0: 5b                       pop    %rbx
17df0dc1: 41 5e                    pop    %r14
17df0dc3: c3                       ret
...
17df0e0c: 48 8d 35 d7 9c b6 ea     lea    -0x15496329(%rip),%rsi  ; -> 0x295aaea "LAST_CLIENT_HEARTBEAT_SESSION"
17df0e18: ba 1d 00 00 00           mov    $0x1d,%edx              ; len = 29
```

**Exact disassembly verification at Option A2 (`0x98a8eb1`) and Option B (`0x98a924a`):**
```asm
; Option A2 (sole caller of vtable+0x18):
098a8f2e: 40 f6 c5 01              test   $0x1,%bpl               ; check bytes
098a8f32: 74 33                    je     098a8f67                ; PATCH: 74 -> eb (jmp 098a8f67)
098a8f34: 49 8b 87 a8 04 00 00     mov    0x4a8(%r15),%rax
...
098a8f64: ff 51 18                 call   *0x18(%rcx)             ; -> 0x17df0ca0
098a8f67: 48 89 df                 mov    %rbx,%rdi               ; destination: unlock mutex guard
098a8f6a: e8 47 62 ed ff           call   0977f1b6

; Option B (persist throttle inside 0x98a924a):
098a9291: 48 81 fe 40 77 1b 00     cmp    $0x1b7740,%rsi          ; anchor: 30-min session TTL
098a92e2: 48 3d 3f 77 1b 00        cmp    $0x1b773f,%rax          ; anchor: 30-min expiry check
...
098a9318: 83 3b 01                 cmpl   $0x1,(%rbx)             ; last_persisted_ts.is_some()
098a931b: 75 1e                    jne    098a933b                ; first write always persists
098a931d: 4c 89 f0                 mov    %r14,%rax
098a9320: 48 2b 43 08              sub    0x8(%rbx),%rax
098a9324: 0f 92 c1                 setb   %cl
098a9327: 48 3d e8 03 00 00        cmp    $0x3e8,%rax             ; PATCH at 0x98a9329: e8 03 00 00 -> a0 bb 0d 00
098a932d: 0f 93 c0                 setae  %al
```

### 2.2 Rust Locator & Loader Integration Sketch

Following [`tag_badges.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sigs/src/desktop/tag_badges.rs) (fail-closed build-ID + `.eh_frame` FDE + exact byte checks, `O(1)` at startup with no locator cache bump required):

#### [NEW] `src/crates/sigs/src/desktop/heartbeat_save.rs`

```rust
//! Verified `LAST_CLIENT_HEARTBEAT_SESSION` persistence patch for Linux Phoenix
//! 0.1.0.2334.
//!
//! Deliberately build-specific and fail-closed: checks the GNU build ID,
//! `.eh_frame` function bounds, surrounding opcodes, and semantic anchors
//! (`"LAST_CLIENT_HEARTBEAT_SESSION"` or the 30-minute TTL constants) before
//! returning a patch site.

use phoenix_hook::image::{BuildId, Image};

use super::LINUX_2334_BUILD_ID;
use crate::Found;

/// A verified instruction patch in the host executable.
#[derive(Clone, Copy, Debug)]
pub struct HeartbeatSavePatch {
   pub at: usize,
   pub patch: &'static [u8],
}

/// Option A1 (Recommended): force `0x17df0ca0` (the dedicated
/// `LAST_CLIENT_HEARTBEAT_SESSION` saver on vtable `0x1aa4ded0+0x18`) onto its
/// stock `Weak::upgrade == None` early return at `0x17df0db9`.
///
/// Leaves the in-memory `HeartbeatSession` (UUID + 30-min rotation), startup
/// read (`0x988dfa0`), account-switch clear (`0x17df0f10`), and every user
/// settings writer untouched.
pub fn heartbeat_save_skip(image: &Image<'_>) -> Found<HeartbeatSavePatch> {
   const FUNC: usize = 0x17df_0ca0;
   const BRANCH: usize = 0x17df_0cb1;
   const TARGET: usize = 0x17df_0db9;
   const KEY_LEA: usize = 0x17df_0e0c;
   const KEY_RVA: usize = 0x0295_aaea;
   const KEY: &[u8] = b"LAST_CLIENT_HEARTBEAT_SESSION";
   // mov r14, [rdi]; cmp r14, -1
   const CHECK: &[u8] = &[0x4c, 0x8b, 0x37, 0x49, 0x83, 0xfe, 0xff];
   // je rel32 (+0x102 -> 0x17df0db9)
   const JE_NEAR: &[u8] = &[0x0f, 0x84, 0x02, 0x01, 0x00, 0x00];
   // add rsp, 0x88; pop rbx; pop r14; ret
   const EPILOGUE: &[u8] = &[0x48, 0x81, 0xc4, 0x88, 0x00, 0x00, 0x00, 0x5b, 0x41, 0x5e, 0xc3];
   // lea rsi, [rip - 0x15496329]  (# 0x295aaea)
   const KEY_LEA_BYTES: &[u8] = &[0x48, 0x8d, 0x35, 0xd7, 0x9c, 0xb6, 0xea];
   // nop; jmp rel32 (reuses existing displacement `02 01 00 00`)
   const PATCH: &[u8] = &[0x90, 0xe9];

   if image.build_id.as_ref().map(BuildId::as_bytes) != Some(&LINUX_2334_BUILD_ID)
      || image.eh_frame_hdr.is_none()
      || image.pointer_width != 8
   {
      return Err("no verified heartbeat save patch for this build".to_owned());
   }
   let base = image
      .segments
      .iter()
      .map(|segment| segment.addr)
      .min()
      .ok_or("no image base")?;
   let at = base.checked_add(BRANCH).ok_or("branch overflow")?;
   let check_at = at.checked_sub(CHECK.len()).ok_or("check underflow")?;
   let target = base.checked_add(TARGET).ok_or("target overflow")?;
   let lea_at = base.checked_add(KEY_LEA).ok_or("lea overflow")?;
   let key_at = base.checked_add(KEY_RVA).ok_or("key overflow")?;
   let (start, end) = image
      .function_bounds(at)
      .ok_or("missing FDE for heartbeat saver")?;
   if !image.is_code(at)
      || start != base.checked_add(FUNC).ok_or("func overflow")?
      || check_at < start
      || target.checked_add(EPILOGUE.len()).is_none_or(|t| t > end)
      || lea_at.checked_add(KEY_LEA_BYTES.len()).is_none_or(|l| l > end)
      || image.read(check_at, CHECK.len()) != Some(CHECK)
      || image.read(at, JE_NEAR.len()) != Some(JE_NEAR)
      || image.read(target, EPILOGUE.len()) != Some(EPILOGUE)
      || image.read(lea_at, KEY_LEA_BYTES.len()) != Some(KEY_LEA_BYTES)
      || image.read(key_at, KEY.len()) != Some(KEY)
   {
      return Err("heartbeat saver bytes changed".to_owned());
   }
   Ok(HeartbeatSavePatch { at, patch: PATCH })
}

/// Option B (Coalescing alternative): widen the 1-second (`0x3e8` ms) persist
/// throttle inside `0x98a924a` to 15 minutes (`900_000 ms` = `0x000d_bba0`).
#[allow(dead_code)]
pub fn heartbeat_save_coalesce_15m(image: &Image<'_>) -> Found<HeartbeatSavePatch> {
   const FUNC: usize = 0x098a_924a;
   const TTL_A: usize = 0x098a_9291;
   const TTL_B: usize = 0x098a_92e2;
   const CMP_AT: usize = 0x098a_9327;
   const IMM_AT: usize = 0x098a_9329;
   // cmp rsi, 0x1b7740 (30 min) and cmp rax, 0x1b773f
   const TTL_A_BYTES: &[u8] = &[0x48, 0x81, 0xfe, 0x40, 0x77, 0x1b, 0x00];
   const TTL_B_BYTES: &[u8] = &[0x48, 0x3d, 0x3f, 0x77, 0x1b, 0x00];
   // setb cl; cmp rax, 0x3e8; setae al
   const WINDOW: &[u8] = &[0x0f, 0x92, 0xc1, 0x48, 0x3d, 0xe8, 0x03, 0x00, 0x00, 0x0f, 0x93, 0xc0];
   // 900_000u32.to_le_bytes() = 15 minutes (positive i32, no sign-extension)
   const COALESCE_15M: &[u8] = &[0xa0, 0xbb, 0x0d, 0x00];

   if image.build_id.as_ref().map(BuildId::as_bytes) != Some(&LINUX_2334_BUILD_ID)
      || image.eh_frame_hdr.is_none()
      || image.pointer_width != 8
   {
      return Err("no verified heartbeat throttle for this build".to_owned());
   }
   let base = image
      .segments
      .iter()
      .map(|segment| segment.addr)
      .min()
      .ok_or("no image base")?;
   let cmp_at = base.checked_add(CMP_AT).ok_or("cmp overflow")?;
   let imm_at = base.checked_add(IMM_AT).ok_or("imm overflow")?;
   let (start, end) = image
      .function_bounds(cmp_at)
      .ok_or("missing FDE for heartbeat throttle")?;
   if !image.is_code(imm_at)
      || start != base.checked_add(FUNC).ok_or("func overflow")?
      || cmp_at + 9 > end
      || image.read(base + TTL_A, TTL_A_BYTES.len()) != Some(TTL_A_BYTES)
      || image.read(base + TTL_B, TTL_B_BYTES.len()) != Some(TTL_B_BYTES)
      || image.read(cmp_at - 3, WINDOW.len()) != Some(WINDOW)
   {
      return Err("heartbeat throttle bytes changed".to_owned());
   }
   Ok(HeartbeatSavePatch { at: imm_at, patch: COALESCE_15M })
}
```

#### Planned File Wiring (After Plan Approval)
- **[NEW] `src/crates/sigs/src/desktop/heartbeat_save.rs`**: Chosen locator (`heartbeat_save_skip` or `heartbeat_save_coalesce_15m`) + unit test verifying branch displacement arithmetic / `imm32` encoding.
- **[MODIFY] [`desktop.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sigs/src/desktop.rs#L42-L46)**: Add `mod heartbeat_save; pub use heartbeat_save::{HeartbeatSavePatch, heartbeat_save_skip};`.
- **[NEW] `src/crates/sleepy-quiet/src/heartbeat.rs`**: Minimal installer matching [`tag_badges.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/tag_badges.rs) + [`expiry.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/expiry.rs): checks opt-out env `SLEEPY_NO_HEARTBEAT_SUPPRESS`, resolves locator, calls `unsafe { image.write_code(found.at, found.patch) }` from `.init_array` before any host thread runs.
- **[MODIFY] [`lib.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/lib.rs#L365-L370)**: Register `mod heartbeat;` and call `timed!("heartbeat save", heartbeat::install(image));` in `prepare()`.
- **[MODIFY] [`main.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sigscan/src/main.rs#L180-L212)**: Add `"heartbeat save"` check under `if abi == x86::Abi::SysV` in `sigscan check`.
- **[MODIFY] [`locs.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/locs.rs#L748)**: Add `assert!(desktop::heartbeat_save_skip(image).is_ok(), "heartbeat save");` to the `file-bench` test.

---

## Task (3): Audit of Other Constant Storage Writes

### 3.1 Libc File-Open Surface Verification

An exhaustive audit of every imported `open`/`open64`/`openat`/`openat64`/`fopen`/`fopen64` call site in `discord-phoenix` confirmed:
- Rust `std::fs` (`0x9711b20`) uses `open64@GOT` (`0x1affaca8`) — **interposed by [`logfile.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/logfile.rs#L70)**.
- SQLite `unixOpen` (`0x185335d4`) uses `open64@PLT` (`0x1a2a18e0`) — **interposed by `logfile.rs`** (intentionally passed through).
- All remaining non-`open64` callers (`open@PLT` 11 refs, `open@GOT` 3 refs, `openat@GOT` 1 ref, `fopen@PLT` 6 refs, `fopen64@PLT` 1 ref) are ONNX Runtime, **`libdave` MLS persisted E2EE keypair (`0x106b6bad`)**, `/dev/random`, `/dev/urandom`, `/dev/sysgenid`, Steam Audio HRTF, OpenSSL `/dev/tty`/BIO, `O_PATH|O_DIRECTORY` probes, and `O_RDONLY` readers. None of Discord's logs, crash queues, or `perf-run.json` bypass `open64`.

### 3.2 Per-Subsystem Write Audit & Safe Suppression Proposals

| Target | Static Evidence in Build 2334 | Current Status | Constant During Calls? | Safe Suppression / Hardening Proposal |
| --- | --- | --- | --- | --- |
| **`device_prefs.json` & `.lock`** | `0x98a8eb1` -> `0x98a924a` (1s throttle) -> `0x17df0ca0` -> `0x17361650` -> `0x17a5e320` (500ms debounce) -> `0x17b888d0` (`flock`, read, full JSON rewrite, `.tmp`, `fsync` × 2). | **Active** (~56 KiB/min reported). | **Yes** | **Patch via Task 2** (Option A1/A2 or B). Eliminates `.lock`, `.tmp`, and `fsync` churn while keeping all ~86 user-setting callers intact. |
| **`perf-run.json`** | Periodic telemetry writer `0x97d5806` (9 callers incl. ~60s heartbeat `0x181938c4`) -> vtable `0x1aa97278+0x20` -> `0x97d8612` (`fn 0x97d8612..0x97d86c2`, sole pointer ref `0x1aa97298`, borrows `(&PathBuf, &[u8]) -> ()`, writes `.tmp` via `open64` + `rename`, discards errors). | **Already suppressed on disk** by [`logfile.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/logfile.rs#L32) (`open64` -> `/dev/null`, `rename` returns `ENOENT` and is ignored) + launcher prune at [`discord-phoenix.sh`](file:///tmp/agy-work/desktop-storage/bin/discord-phoenix.sh#L141). | Syscalls every ~60s; **0 bytes to disk** | Current suppression is safe and zero-byte when `LIBDISCORD_DATA_DIR` contains `/discord-phoenix/`. Optional hardening: (a) match `path.ends_with(b"/perf-run.json") \|\| contains(path, b"perf-run.json.tmp")` if custom data dirs matter, or (b) 1-byte `ret` (`0xc3`) on `0x97d8612` to skip the periodic syscalls completely. |
| **Crash queue (`crashes/sentry-queue/`, `crashes/sentry-user`)** | `sentry-queue` (`0x13470cca` -> `0x1347014e`) and `sentry-user` (`0x13478590`/`0x1347870c`) open via Rust `std::fs` (`open64`). Crash handler subprocess blocked via `posix_spawnp`/`execvp` in [`crash.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/crash.rs). | **Already suppressed** by [`logfile.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/logfile.rs#L31) (`/discord-phoenix/crashes/`) + [`crash.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/crash.rs) + launcher cleanup ([`discord-phoenix.sh`](file:///tmp/agy-work/desktop-storage/bin/discord-phoenix.sh#L136-L140)). | No (0 bytes to disk) | Already safely suppressed; no change required. |
| **Logs (`logs/`, `voice-logs/`, `rtc-event-log-*.jsonl`, `media_engine.jsonl`)** | `discord-desktop.log` (`0x9748e80`), `libdiscord.log` (`0x9776354`), `discord_clips.log` (`0x9726e08`), and `voice-logs/` (`0x17b8be60`, `0x17d151c5`) all use `open64`. `rtc-event-log-*.jsonl` (`0x100e73b0`/`0x10136cd0`, rodata `0x5e21a47`) is debug-flag gated and explicitly targets the `voice-logs/` folder. `media_engine.jsonl` (`0x2dd53d7`) is only an in-memory bug-report upload attachment name. | **Already suppressed** by [`logfile.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sleepy-quiet/src/logfile.rs#L28-L30) (`.log`/`.log.` under `/discord-phoenix/logs/` and everything under `/discord-phoenix/voice-logs/`). | No (0 bytes to disk) | Already safely suppressed. (Do **not** broaden `/discord-phoenix/logs/` to match `discord-desktop.lock`.) |
| **SQLite `store/<account>/cache.sqlite`, `-wal`, `-shm`** | `0x18319db0` -> `0x18352200` configures `busy_timeout = 5s`, `PRAGMA page_size = 8192`, `auto_vacuum = INCREMENTAL`, `journal_mode = WAL`, `synchronous = NORMAL`, `foreign_keys = OFF`, `mmap_size = 1 GiB` (`0x40000000`), `cache_size = -2000` (~2 MiB), **`wal_autocheckpoint = 1000`** (`0x3e8`, ~8 MiB). `0x18372240`/`0x18372e50` (`0x1aa3fb28`/`0x1aa3fb30`) run `PRAGMA wal_checkpoint(TRUNCATE)`. Holds rebuildable server-state cache (`meta`, `users`, `members`, `messages`, `guilds`, `relationships`, `channels`). | **Disk-backed** in build 2334 (tmpfs was removed in [`discord-phoenix.sh`](file:///tmp/agy-work/desktop-storage/bin/discord-phoenix.sh#L4-L5) to save ~37 MiB RAM). Nov 28 baseline measured **~14 MB/min** (`7.2 MB / 30 s`) on WAL+SHM+checkpoints. | **Likely largest remaining writer** *(exact call-time rate on 2334 is not statically determinable; depends on gateway traffic)* | **NEVER redirect to `/dev/null`** (corrupts SQLite). Safe options if SSD wear is the priority: (1) **Opt-in tmpfs `store/`** in launcher (e.g., `SLEEPY_TMPFS_STORE=1` -> `$XDG_RUNTIME_DIR/discord-phoenix/store`, zero SSD writes, costs ~35–37 MiB RAM, safe because cache rebuilds cleanly from gateway); or (2) **Widen `wal_autocheckpoint`** at `0x18319dc1` (`movabs $0x3e8000007d0, %rax`, upper `u32` `0x3e8` = 1000 pages -> e.g. `4000`–`8000` pages), reducing checkpoint rewrites while still keeping WAL writes on disk (trade-off: larger `-wal` file and slower cold reopen after unclean kill). |
| **Lock files** | `device_prefs.json.lock` (`0x17c88780`) churns on every heartbeat flush. `app.lock`, `accounts/*/instance.lock`, `logs/discord-desktop.lock`, `move.lock`, `quiet.json.lock` are startup/single-instance/on-demand only. | Passed through `logfile.rs`. | Only `device_prefs.json.lock` (fixed by Task 2) | **Do NOT suppress or redirect lockfiles** (breaks single-instance detection and safe concurrent access). Task 2 automatically eliminates `device_prefs.json.lock` churn. |
| **Auth / Voice / Runtime State** | `secrets.json`, `session.json`, `modules/state.json`, `libdave` MLS persisted keypair (`0x106b6bad`), `libdiscord.voice.device_frecency` (`0x1621a7d0`/`0x16369ff0`), `libdiscord.http_cookies`. | Passed through. | No (event-driven: login, call device change, Set-Cookie) | **Must remain persistent on disk.** Do not suppress. |

---

## Task (4): Login & Session Reliability Risk Assessment

### 4.1 Verified Consumers of `LAST_CLIENT_HEARTBEAT_SESSION` (`client_heartbeat_session_id`)

Every static consumer of the `HeartbeatSession` UUID in build 2334 was traced:
1. **`/science` analytics events** (`0x98a7bab` -> `0x98a8eb1`) — dropped by Sleepy's HTTP `notrack` filter when `disableAnalytics` is enabled.
2. **`client_heartbeat` analytics loop** (`0x177a6160` -> `0x17a5d3e0`) — telemetry heartbeat event.
3. **`X-Super-Properties` header** (`[rbx+0x690]` -> `0x192e5a06`, serialized alongside `launch_signature` and `client_app_state`).
4. **Quest/ad telemetry endpoints** (`0x18abecb0` `/quests/earned-decision`, `0x18b041b3` alongside `client_ad_session_id`).

### 4.2 Independence from Login, Gateway, and Voice Sessions

- **Authentication (`secrets.json`) & Account State (`session.json`)**: Completely separate files and code paths; untouched by Task 2.
- **Gateway Session ID & Resume Token**: Managed in the gateway state machine; independent of `HeartbeatSession`.
- **Voice / E2EE (`libdave` MLS keypair at `0x106b6bad`)**: Separate persistence path; untouched.
- **HTTP Cookies (`libdiscord.http_cookies` in `device_prefs.json`)**: Stored via generic device-pref setters, NOT via `0x17df0ca0`/`0x17361650`; continues to persist normally.

### 4.3 Residual Risks & Static Analysis Limits

| Risk Area | Assessment | Mitigation / Notes |
| --- | --- | --- |
| **Option A1/A2 (Full Suppression): Restart within 30 min generates a new `client_heartbeat_session_id`** | **Low / None locally.** While Discord runs, `0x98a924a` still maintains a valid v4 UUID and updates `lastUsedTimestamp` in RAM, so `X-Super-Properties` and in-process telemetry carry a valid, consistent UUID for the entire run. Only a restart within 30 minutes produces a fresh UUID instead of resuming the prior process's analytics UUID. | **Not statically determinable:** Whether Discord's backend uses cross-restart `client_heartbeat_session_id` continuity in `X-Super-Properties` for any server-side heuristic (e.g., anti-abuse scoring or quest tracking). If you want zero server-observable difference across short restarts, choose **Option B (15-min coalescing)** instead of Option A. |
| **Stale pre-patch `LAST_CLIENT_HEARTBEAT_SESSION` already in `device_prefs.json`** | **None.** Startup `0x988dfa0` checks `now_ms - lastUsedTimestamp <= 30 min` (`0x1b773f`); any older entry is ignored and replaced in RAM. Account switch/logout still calls `0x17df0f10` (`vtable+0x20`) and cleans up the key if its UUID matches. | No manual cleanup of `device_prefs.json` required. |
| **Future Phoenix build upgrade** | **Fail-closed (safe).** Build ID + `.eh_frame` + exact opcode/string checks refuse to patch on any newer binary and log a warning, leaving stock behavior intact. | Same pattern as [`tag_badges.rs`](file:///tmp/agy-work/desktop-storage/src/crates/sigs/src/desktop/tag_badges.rs). |
| **If `store/` is moved to tmpfs (optional Task 3)** | **No login loss, minor cold-start cost.** Next boot after reboot re-fetches guild/channel/message cache from the gateway (takes a few seconds) and consumes ~35–37 MiB RAM in tmpfs. Never put `secrets.json`, `session.json`, `device_prefs.json`, or `libdave` keys on tmpfs. | Keep opt-in via launcher env var if desired. |
| **What NOT to suppress (High Risk)** | Suppressing `device_prefs.json` globally in `logfile.rs`, blocking `libdiscord.http_cookies`, redirecting `cache.sqlite` to `/dev/null`, redirecting `.lock` files, or touching `secrets.json`/`session.json`/`libdave` **would** break user settings, cookies/Cloudflare continuity, SQLite integrity, single-instance locking, or E2EE voice identity. | Explicitly excluded from this plan. |

---

## Verification Plan (Post-Approval)

> [!IMPORTANT]
> No build, test, or live client execution has been run during this read-only planning phase.

### Automated Verification (After Implementing Approved Changes)
```sh
cd discord/desktop/source
cargo test -p phoenix-sigs -p sleepy-quiet
cargo clippy -p phoenix-sigs -p sleepy-quiet --all-targets -- -D warnings
cargo run -p sigscan -- ../../bin/discord-phoenix check
cargo test -p sleepy-quiet --features file-bench -- cache_round_trips_on_the_real_binary
```
- Confirm `sigscan check` reports `ok    heartbeat save` with the exact build-2334 RVA and exits 0.
- Unit tests in `heartbeat_save.rs` verify exact target displacement math (Option A1/A2) or `imm32` encoding & non-sign-extension bounds (Option B).

### Manual Runtime Verification (Performed by User After Restarting Outside a Voice Call)
1. **Confirm patch applied**: Launch once with `QUIET_STDERR=1` and check for the `heartbeat save:` info log line (no warning/error).
2. **Confirm zero heartbeat churn during a voice call**:
   - Record `stat -c '%y %s' ~/.local/share/discord-phoenix/discord-phoenix/device_prefs.json` before joining a voice call.
   - Stay in a voice call for 2–5 minutes without changing settings; re-run `stat` (or `inotifywait -m` on the data directory) and verify `device_prefs.json` mtime does **not** jump (Option A) or writes at most once per 15 min (Option B).
3. **Confirm user settings still persist**:
   - Toggle a real client setting (e.g., input sensitivity, soundboard volume, or appearance setting), wait >1 second (past the 500 ms debounce), verify `device_prefs.json` mtime updates, restart Discord, and verify the setting persisted.
4. **Confirm login & voice stability**:
   - Restart Discord twice within 5 minutes; confirm login, gateway resume/connect, and E2EE voice calls work normally.
5. **Measure remaining disk I/O (optional, for Task 3 decision)**:
   - Run `fatrace` or `inotifywait -mr ~/.local/share/discord-phoenix/discord-phoenix` during a call to measure actual build-2334 `cache.sqlite-wal` write rate before deciding whether tmpfs `store/` is needed.

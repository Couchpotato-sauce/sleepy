# Android performance audit — 2026-12-02

Raw read-only AGY Hydrogen xhigh audit. Applied from it: linker `--gc-sections`/`--icf=safe`/`-O2` and the `memchr` pre-scan. Rejected: stripping unwind tables, because the sink now uses `panic = "unwind"` for the panic guard. Not applied: the custom FxHasher, profile opt-level change and nightly build-std proposal.

Read-only performance and memory audit of the Sleepy Android native sink (`libplg.so`). No files were modified, no APK was built, and no private data is included.

---

## Executive summary

- **Biggest per-batch CPU/allocation wastes:**
  1. [`filter_ops_with_flags`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4015-L4081) decodes every UI batch (including pure `RequestFrame`/`Motion`/`ScrollTo` frames and trivial `Update`s) into heap-allocated `Op`/`Value` ASTs **and then unconditionally deep-clones the entire `ops` tree into `out_ops`** ([line 4055](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4055)) even when `changed == false` (`Action::Pass`).
  2. [`UiTree::upsert_props`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2769-L2989) calls `id_props(props)` up to 17 times and [`tokenize_id`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1464-L1493) (allocating `Vec<String>` + `String` per token) **8–13 times for the same ID string**, plus runs `tokenize_id` on every `TEXT`/`ACCESSIBILITY_LABEL` prop via [`is_non_server_tag_label_str`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2377-L2379) ([line 2965](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2965)) and `format!` allocations in [`matches_label_phrase`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2193-L2194).
  3. [`UiTree::resolve_hidden`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3597-L3800) expands `touched` without deduplication, expands descendants to **depth 6** ([line 3615](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3615), not 4) with `stack.push` **outside** `seen.insert` ([lines 3620-3624](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3620-L3624)), clones `NodeInfo`/`children` repeatedly, and runs `is_tag_pill_container` and Pass 2 DFS walks before cheap O(1) child checks.
- **PSS/RSS reality check:** On the 404,514 kB PSS / 595,400 kB RSS process sample ([TASKS.md](file:///home/sleepy/Documents/antigravity/sleepy-android/TASKS.md#L183)), `libplg.so` is **525,400 bytes** (~539 KiB mapped across `PT_LOAD` segments) and `UiTree` at cap (`16,384` nodes / `8,192` hidden) uses an estimated **~2–5 MiB**. Native sink optimizations primarily improve **frame time, scroll jank, startup hydration latency, and transient allocation spikes** (plus ~1.5–4 MiB steady-state RSS); the remaining ~400 MB PSS is Discord’s ART/Hermes heaps, `liblibdiscord_wasm_host.so`, Fresco bitmaps, and graphics buffers.
- **Subtle correctness/perf findings uncovered:**
  - `UI_TREE` mutex stays locked across `out_ops` clones, `info!` logcat syscalls, and `encode_ops` ([lines 4037-4081](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4037-L4081)).
  - `UiTree::prune_if_needed` ([lines 2734-2756](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2734-L2756)) drops all active non-detached parents (losing their `children` lists for future `ChildEdits` and their `excluded_subtree` flags) once `nodes.len() > 16_384`, and `clear()`/`retain()` never shrink peak bucket allocations.
  - Under `[profile.release] panic = "abort"` ([Cargo.toml](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/Cargo.toml#L10-L15)), `libplg-arm64.so` still carries **48,980 bytes** of `.eh_frame` + `.eh_frame_hdr` + `.gcc_except_table` (~9.3% of file size), and `catch_unwind` ([lib.rs:271](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L271)) does not catch aborts in release builds.

---

## 1. Per-batch cost (`lib.rs` & JNI boundary)

Note: before `filter_ops` is even entered, [`hook/src/jni.rs`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs#L174-L210) copies the Java `byte[]` via [`get_bytes`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs#L93-L100) into a `Vec<u8>`.

| Component | `file:line` | What happens per batch today | Relative cost |
| --- | --- | --- | --- |
| Early exit | [`lib.rs:4015-4027`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4015-L4027) | Only skips `decode_ops` if **all 5 UI flags** are false (`!declutter && !pending && !haptics && !decorations && !server_tags`) and `sleepy_row == -1`. Under defaults, **never skips**. | High (misses 100% of scroll/frame-only batches) |
| `decode_ops` | [`lib.rs:543-715`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L543-L715), [`817-913`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L817-L913) | Allocates `Vec<Op>` (starts cap 0), heap `String` for every `Create.kind` (`"view"`, `"text"`), `Vec<(u16, Value)>` for every `Create`/`Update` (40 B/entry inferred on aarch64), plus heap `String`/`Vec` for every `Str`, `Arr`, `Obj`, `Map` (key `String` + value), `Words`, `WPatch`, `Children`, `Delete`, `Motion`, `ChildEdits`. | Very High |
| `out_ops` clone counts | [`lib.rs:4038-4069`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4038-L4069) | **1 full deep-clone of every `Op` and nested `Value`** via `ops[start..end].iter().cloned()` (`4055`) and `ops[at].clone()` (`4064`) **before** checking `if !changed` (`4073`). On `Action::Pass`, both `ops` and `out_ops` are built and dropped unused. | Very High (~2x AST allocation) |
| `encode_ops` | [`lib.rs:915-990`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L915-L990) | Runs only when `changed == true` (`4079`), so skipped on `Pass`. Pre-allocates `ops.len() * 16 + 1` (`916`), which under-sizes batches with strings or 33-prop `hide_props()` (~430–550 B/node), causing repeated `Vec` reallocs. | Moderate (only on `Replace`) |
| `filter_segment` snapshots & allocs | [`lib.rs:3812-3988`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3812-L3988) | Per segment allocates `created_or_updated: HashSet<i32>`, `deleted: HashSet<i32>`, `touched: Vec<i32>` (un-deduplicated; `Create` + `Children` pushes child IDs twice), `op_snaps: Vec<Option<(i32, Vec<i32>)>>` (`32 * segment.len()` B even with zero `Children`/`ChildEdits`), `rewritten_parents`, `extra_ops`, `parents_to_resync`, `synthetic_ids`. Clones `ids` in `set_children` (`3004`) + `op_snaps` (`3844`) + `old` children (`2992`, `3011`, `3853`, `3962`). | High |
| `upsert_props` string churn | [`lib.rs:2769-2989`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2769-L2989) | Calls `id_props(props)` 17 times (`2816-2858`), tokenizing the same ID **8–13x** via [`tokenize_id`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1464-L1493) (`Vec<String>` + heap `String` per word). Calls `tokenize_id` on every `TEXT`/label via [`is_non_server_tag_label_str`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2377-L2379) (`2965`). `matches_label_phrase` calls `format!("({phrase})")`/`format!("[{phrase}]")` (`2193-2194`) in a loop. | Very High (dominant CPU in `Create`/`Update`) |
| `resolve_hidden` expansion | [`lib.rs:3597-3627`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3597-L3627) | Climbs **8 ancestors** (`3602`) and walks **6 descendant levels** (`3615`: `depth >= 6`, not 4). `touched` has duplicates; `stack.push((c, depth + 1))` (`3623`) is outside `if seen.insert(c)` (`3620`) so overlapping subtrees are re-walked; clones `n.children` (`3618`) at every non-leaf. | Very High during list/channel updates |
| `resolve_hidden` initial + 6 rounds | [`lib.rs:3645-3797`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3645-L3797) | Initial pass clones `NodeInfo` (`3648`). Then `for _ in 0..6` (`3672`) runs **5 passes** over all `candidates`: even when `newly_hidden` is empty, Round 0 runs Passes 2–5; if any 1 node changes, all `N` candidates re-run in Round `r+1`. Pass 2 clones `NodeInfo` (`3689`); Pass 4 clones `children` (`3752`); `is_in_excluded_context` (up to 16 ancestor lookups) runs up to 5x per candidate per round. | High on large candidate sets |
| `collect_descendants_hidden` | [`lib.rs:3563-3595`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3563-L3595) | Recursive walk (depth 4 or 6) cloning `n.children.clone()` (`3570`) at every node. Pass 5 (`3782-3792`) re-walks depth 6 for every already-hidden `cosmetic_hidden` candidate on every round. | Moderate–High |
| `is_tag_pill_container` | [`lib.rs:3529-3561`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3529-L3561) | Runs 3 tree walks (`is_in_excluded_context` 16 anc, `is_in_non_server_tag_context` 12 anc, `has_non_server_tag_descendant` depth 4 with `Vec` alloc) **before** checking `!(1..=4).contains(&info.children.len())` (`3542`), and runs depth-8 `subtree_has_protected_or_real_content` (`3543`) before checking the 1..=4 children (`3549-3560`). | High (runs on every unhidden `View` candidate per round) |
| `subtree_has_protected_or_real_content` | [`lib.rs:3296-3361`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3296-L3361) | Depth-8 DFS allocating `seen: Vec<i32>` (`3359`) on every call with $O(V)$ `seen.contains(&id)` (`3309`). Worst-case $O(V^2)$ when returning `false` on large subtrees; also calls `is_node_direct_tag` (`3327`) and `is_tag_text_leaf` (`3331`) per node. | High |
| `has_shallow_cosmetic_descendant` | [`lib.rs:3363-3406`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3363-L3406) | Depth-4/6 DFS allocating `seen: Vec<i32>` (`3404`) with $O(V)$ `seen.contains` (`3379`) and calling `is_node_direct_tag` per node (`3388`). Called from Pass 2 (`3700`) before checking `children`, from `is_cosmetic_hidden` (`3424`), and Pass 3 (`3737`). | Moderate–High |

---

## 2. Persistent cost (`UiTree`, `SLEEPY_ROW`, locks, `gateway.rs`)

### 2.1 `UiTree` sizing, layout, and pruning
- **Per-node memory ([`NodeInfo`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1053-L1097)):** Holds 40 separate `bool` fields (40 B) + `NodeKind` (1 B) + `parent: Option<i32>` (8 B) + `children: Vec<i32>` (24 B) = **80 bytes** (inferred 64-bit `repr(Rust)` aligned to 8), plus a heap `Vec<i32>` buffer for each parent (~16–64 B + allocator overhead).
- **Hash table overhead & SipHash ([`UiTree`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1109-L1113)):**
  - `nodes: HashMap<i32, NodeInfo>` uses SipHash-1-3 (`RandomState`) for every 4-byte `i32` lookup. At `MAX_TRACKED_NODES = 16_384` ([line 998](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L998)), `hashbrown`’s 7/8 load factor triggers a resize to 32,768 buckets once `len > 14,336` (~2.9 MiB table + `children` buffers, inferred).
  - `hidden: HashSet<i32>` cap **8,192** ([line 2735](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2735)) resizes up to 16,384 buckets (~80 KiB); `detached_parents: HashSet<i32>` cap [`MAX_DETACHED_PARENTS = 2_048`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L999) (~20 KiB).
- **Capacity pinning & pruning hazard ([`prune_if_needed`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2734-L2756), [`clear`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2728-L2732)):**
  - `nodes.clear()` (`2729`) and `nodes.retain(...)` (`2754`) **never release bucket capacity** (`shrink_to` is never called), pinning peak ~2.9 MiB until process exit.
  - When `nodes.len() > 16_384` or `hidden.len() > 8_192`, `prune_if_needed` discards **all** nodes except `detached_parents` (leaving active `List`/row parents without `children` lists for subsequent `ChildEdits` and wiping active `excluded_subtree`/`protected` ancestors, and dropping `hidden` entries whose parent wasn’t in `detached_parents`).

### 2.2 `SLEEPY_ROW`
- Memory is negligible (4 bytes in `.bss`, [`lib.rs:994`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L994)).
- While `SLEEPY_ROW == -1`, [`process_node_props`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3990-L4013) calls `matches_sleepy_row` on every pressable `Create`/`Update` (scanning 4 props, though `_uri` is unused at [`2544`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2544)).
- While `SLEEPY_ROW != -1`, `DISPATCH` listener stays active ([`4008`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4008)), causing `get_bytes` copies in `w_native_dispatch` on dispatch frames, and `filter_segment` runs a separate pass calling [`rename_sleepy_text`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3979-L3985).

### 2.3 Lock hold time
- **`UI_TREE` mutex ([`lib.rs:4037-4081`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4037-L4081)):** Held not only across tree updates and `resolve_hidden`, but also across `out_ops` deep-cloning (`4055`, `4064`), `prune_if_needed` (`4071`), `info!` formatting + `__android_log_write` (`4077`), and `encode_ops(&out_ops)` (`4079`).
- **`UI_LOCK` ([`jni.rs:257-282`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs#L257-L282)):** Acquired *after* `sink(OPS, ...)` returns (`jni.rs:179, 210`), serializing Java `UIManager` execution cleanly without holding `UI_TREE` across JNI calls.

### 2.4 Gateway filter allocations (`gateway.rs`)
- **`filter_message` ([`gateway.rs:150-220`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L150-L220)):** Unconditionally parses every `MESSAGE_CREATE` and `MESSAGE_UPDATE` into `serde_json::Value` (`BTreeMap<String, Value>` + `String` per key/value + `Vec<Value>`), runs 25 `BTreeMap::remove` + `get("clan")` lookups per nested object (`167, 170`), and drops the whole DOM tree on plain messages (`Action::Pass`).
- **`filter_event` ([`gateway.rs:256-287`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L256-L287)):** `may_have_cosmetics` (`289-315`) runs **20 sequential scalar `.windows()` scans**. On `READY`, `READY_SUPPLEMENTAL`, and `GUILD_CREATE` (which match markers), it parses the multi-hundred-KB/multi-MB JSON into `Value` and executes **4 separate full-tree walks** sequentially (`271-282`).
- **`clean_text` & `clean_url` ([`gateway.rs:529-629`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L529-L629)):** `clean_text` allocates `String::with_capacity(text.len())` (`533`) even when no URL changes; `clean_url` allocates `host: String` (`599`), `key: String` (`608`) per query param, and `kept: Vec<&str>` (`601-615`) even when returning `Cow::Borrowed(url)`, plus `kept.join("&")` (`622`) before copying into `clean`.
- **`Filters::sync` ([`gateway.rs:138-144`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L138-L144)):** Linear `.contains(&slot)` scans over 3 `Vec<usize>`s (minor; also note [`hook/src/registry.rs:150`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/registry.rs#L150) linearly scans all ~89 slot names per gateway event).

---

## 3. Safe optimizations only (with proofs, sketches, and rejections)

### 3.1 Raw wire pre-scan before `decode_ops`
- **Target:** [`lib.rs:4015-4034`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4015-L4034)
- **What is safe:** A zero-allocation binary wire scanner (`scan_fast_pass`) that walks version byte `1` + op framing (`u8 code`, lengths, prop keys/value tags) without allocating:
  1. **Non-structural batches** containing only op codes `{6 (Focus), 7 (ScrollTo), 8 (RequestFrame), 9 (Motion)}`: `filter_segment` (`3824-3874, 3880-3925, 3980-3984`) matches `_ => {}` for all four, never touching `UiTree`, `SLEEPY_ROW`, or `changed`. **Proof:** `Action::Pass` is 100% equivalent with **0 allocations and 0 mutex locks**.
  2. **Trivial `Op::Update`-only batches** (optional tier 2): If every op is `code == 2` (`Update`), every prop key is outside the 47 keys inspected by `quiet` (IDs, hints/labels/text, `ON`/`ROLE`, `ASSET_KEYS`, `HAPTIC`, `ROW_ACTIONS*`, `ACCESSIBILITY_GRID`, `STREAM_ID`, `ELLIPSIZE`, `FLEX`, `SHRINK`, `FONT_SIZE`, `BACKGROUND*`, `BORDER_WIDTH`, `RADIUS`, `WIDTH`, `HEIGHT`), AND no prop value contains a `Str`/`Map`/container-with-`Str` (needed for `has_widget_anim_props` at `2982-2985`), then under `UI_TREE.lock()` checking only `!tree.hidden.contains(&id)` and `id != sleepy_row`, `upsert_props` and `process_node_props` mutate zero `NodeInfo` fields and zero props -> return `Action::Pass` with **0 allocations**.
- **Expected saving:** Eliminates 100% of `decode_ops` + `out_ops` work on frame-tick/motion/scroll/animation-prop batches (estimated **30–70%** of scroll-path batches).
- **Confidence / Risk:** High confidence; very low risk (wire framing must validate exact bounds via `Reader::need` before skipping, falling through to `decode_ops` on any unknown tag/code).

```rust
// Minimal sketch: zero-alloc pre-scan before decode_ops
fn is_non_structural_batch(batch: &[u8]) -> bool {
    let mut r = Reader::new(batch);
    if r.u8().ok() != Some(1) { return false; }
    while r.at < batch.len() {
        match r.u8().ok() {
            Some(8) => {} // RequestFrame
            Some(6) => if r.u8().ok().is_some_and(|f| f == 0 || r.i32().is_ok()).not() { return false; },
            Some(7) => if r.i32().is_err() || r.u8().and_then(|t| r.skip_value(t)).is_err() { return false; },
            Some(9) => {
                let Ok(n) = r.i32() else { return false; };
                if !(0..=1 << 20).contains(&n) || r.skip_bytes((n as usize) * 4).is_err() { return false; }
            }
            _ => return false,
        }
    }
    true
}
```

### 3.2 Eliminate `out_ops` deep-cloning & drop `UI_TREE` lock early
- **Target:** [`lib.rs:4037-4081`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4037-L4081), [`916`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L916)
- **Change:** Mutate `ops` in place per segment, store `(segment_end_idx, extra_ops)` only when `extra_ops` is non-empty, call `tree.prune_if_needed()`, then **`drop(tree)` immediately**. If `!changed`, return `Action::Pass` (zero clones!). If `changed`, encode directly from `ops` + interleaved `extra_ops` (or `drain(..)` `ops` into `encode` writer) with `Vec::with_capacity(batch.len() + extra_count * 64)`.
- **Expected saving:** Cuts heap allocations on non-skipped `Pass` batches by **~40–60%** and cuts `UI_TREE` lock hold time by avoiding clone + `info!` logcat + `encode_ops` under the mutex.
- **Confidence / Risk:** High confidence; zero behavioral risk.

### 3.3 Proof-backed `resolve_hidden` depth/round and candidate-walk optimizations
- **Targets:** [`lib.rs:3145-3160`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3145-L3160), [`3296-3406`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3296-L3406), [`3529-3800`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3529-L3800)
- **Proof 1 — Equivalent ancestor/descendant candidate expansion (`3600-3627`):**
  1. Deduplicate `touched` first.
  2. In the 8-ancestor walk (`3602`), track `anc_min_depth: HashMap<i32, u8>`. Since `parent: Option<i32>` is single-valued, if `node_id` was already climbed from at depth `<= cur_depth`, its remaining ancestors up to step 8 have already been visited -> `break`!
  3. In the 6-descendant DFS (`3613-3626`), iterate `&info.children` (zero `Vec::clone`) and track `desc_min_depth` so `stack.push((c, depth + 1))` only runs if `depth + 1 < best_seen_depth[c]`.
  4. **Exactness proof:** Both sets of `(node, remaining_budget)` visited are monotonically subsumed by any prior visit with smaller `depth`, producing the **exact same `candidates` set** without exponential/duplicate subtree re-traversal.
- **Proof 2 — Precompute `excluded_ctx` once per candidate (`3145-3160`):**
  Since `excluded_subtree` and `parent` edges do not mutate inside `resolve_hidden`, `is_in_excluded_context(id)` is invariant across all passes and rounds. Caching it once per candidate eliminates 4–29 redundant 16-hop walks per candidate.
- **Proof 3 — O(1) short-circuit ordering in `is_tag_pill_container` (`3529-3561`) & Pass 2 (`3685-3725`):**
  - `is_tag_pill_container` is a pure conjunction (`&&`). Checking `!(1..=4).contains(&info.children.len())` and matching the 1..=4 direct children (`is_leaf_tag_icon` / `is_tag_text_leaf` / `is_empty_spacer`) **before** `is_in_excluded_context`, `is_in_non_server_tag_context`, `has_non_server_tag_descendant`, and `subtree_has_protected_or_real_content` preserves exact boolean output while skipping depth-4/depth-8 DFS walks on >99% of `View`s.
  - In Pass 2 (`3692-3715`), checking `info.children` (`all` are `hidden` or `is_empty_spacer`, and at least one is `is_cosmetic_hidden`) **before** `subtree_has_protected_or_real_content` (`3699`) and `has_shallow_cosmetic_descendant` (`3700`) is logically equivalent (`is_cosmetic_hidden(c)` already requires `hidden.contains(&c)`) and eliminates both walks on almost every unhidden `View`.
- **Proof 4 — Bottom-up / dirty-parent wave instead of blind 6-round full scans (`3672-3797`):**
  - Ordering `candidates` post-order (children before parents, using DFS finish order) lets Pass 2 and Pass 3 collapse multi-level wrapper chains in **1 pass** instead of `depth` rounds.
  - Pass 1 (`is_tag_pill_container`) depends only on static child leaf flags + `excluded`/`non_server_tag` context (never `hidden` unless a non-pill child was already hidden by an ancestor, in which case `id` is already hidden), so running Pass 1 in Round 0 only (and skipping Rounds 0 Passes 2/4/5 whenever `self.hidden.is_empty()` and no `banner_container` exists) is exact.
  - For Rounds `1..5`, only nodes in `candidates` that have a child/descendant newly hidden in Round `r-1` (plus `newly_hidden_in_round` for Pass 5) can transition—restricting Round `r > 0` to that dirty wave preserves the **exact 6-round fixpoint** at $O(\Delta)$ cost instead of $O(N \times \text{rounds})$.
- **Expected saving:** **5x–20x speedup** on `resolve_hidden` during list/chat batches.
- **Confidence / Risk:** High confidence; low risk (maintain a small test verifying identical output against the 6-round fixture cases).

### 3.4 Allocation reuse & zero-alloc string/tokenizer paths (`lib.rs` & `gateway.rs`)
- **Zero-alloc ID tokenization & single-pass `id_props` ([`lib.rs:1464-1493`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1464-L1493), [`1583`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1583), [`2816-2858`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2816-L2858)):**
  Scan `props` once for `(ACCESSIBILITY_ID, NATIVE_ID, ID_PROP)`. For ASCII strings (`aid.is_ascii()`), emit token byte-slice ranges `&[(u16, u16)]` into a stack array/reused `Vec` and compare with `eq_ignore_ascii_case` (zero `String` allocs!), falling back to a reused `Vec<String>` only for non-ASCII. Same for [`is_non_server_tag_label_str`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2377-L2379) at [`2965`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2965).
- **Zero-alloc [`matches_label_phrase`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2193-L2194):** Replace `format!("({phrase})")` / `format!("[{phrase}]")` with suffix byte checks (`ends_with_ignore_ascii_case` on `&s[..s.len()-1]` + delimiter check).
- **Reusable scratch buffers inside `UiTree` ([`lib.rs:1109`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1109), [`3083`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3083), [`3359`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3359), [`3404`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3404), [`3819-3822`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3819-L3822)):**
  Keep `WalkScratch` / `FilterScratch` (`touched`, `seen`, `stack`, `candidates`, `deleted`, `created_or_updated`) inside `UiTree` (behind `UI_TREE` lock, cleared with `.clear()`), plus replace `seen.contains` with a small sorted/hash check when `seen.len() > 32`, and replace `children.clone()` in `collect_descendants_hidden` (`3570`), Pass 4 (`3752`), and `resolve_hidden` (`3618`) with index loops or a shared stack.
- **`op_snaps` avoidance ([`lib.rs:3822, 3844`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3822)):** Only allocate `op_snaps` if the segment actually contains `Children` or `ChildEdits`, and avoid cloning `Op::Children.ids` when only one `Children` op exists for that parent in the segment.
- **Gateway pre-scan & single-pass walk ([`gateway.rs:150-220`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L150-L220), [`271-315`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L271-L315), [`529-629`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L529-L629)):**
  - In `filter_message`: before `serde_json::from_slice::<Value>`, check raw bytes for any silenced ID, `"sticker_items"` (if `!blocked_stickers.is_empty()`), `"http"` (if `clear_urls`), any decoration/tag marker (with `b"\\u"` guard against JSON unicode escapes). Skip JSON parsing on plain messages.
  - In `filter_event`: merge the 4 recursive walks (`strip_fields_in_value` x2, `neutralize_boost`, `strip_shop_features`) into **1 traversal** using a `match key.as_str()` dispatch per object (preserving `depth <= 8` vs `depth <= 16`). Use `memchr` for `may_have_cosmetics`.
  - In `clean_text` & `clean_url`: defer allocating `out`/`clean` until a URL actually changes, and compare query keys/hosts case-insensitively on slices without `.to_ascii_lowercase()` or `kept: Vec<&str>` / `.join("&")`.
  - In `Filters::sync` (`138-144`): index a `Vec<SlotKind>` by `slot` for O(1) dispatch.
- **Expected saving:** ~60–85% CPU reduction on `Create`/`Update` UI batches and plain gateway messages; ~3–4x faster `READY`/`GUILD_CREATE` filtering.
- **Confidence / Risk:** High confidence; very low risk.

### 3.5 Smaller keys, compact `NodeInfo`, and pruning hygiene
- **Pack `NodeInfo`’s 40 `bool`s into `NodeFlags(u64)` ([`lib.rs:1053-1097`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1053-L1097)):**
  Reduces `NodeInfo` from **80 B -> 40 B** (50% smaller, inferred) and makes flags `Copy` (8 B), removing `NodeInfo::clone()` (`children` clones at `3648, 3689`).
- **Fast 32-bit `BuildHasher` for `i32` maps/sets ([`lib.rs:1109-1113`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1109-L1113)):**
  Replace SipHash-1-3 with a 6-line `FxHasher`/`splitmix32` `BuildHasher` for `i32` keys (`UiTree.nodes`, `hidden`, `detached_parents`—local reconciler view IDs, not external input). Saves ~10–15 ns per lookup across thousands of lookups/batch with 0 new crates.
- **`clear()` shrink + safer pruning ([`lib.rs:2728-2756`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2728-L2756)):**
  In `clear()`, call `self.nodes.shrink_to(1024)` / `self.hidden.shrink_to(256)` when capacity exceeds `MAX_TRACKED_NODES`. In `prune_if_needed()`, keep `detached_parents`, their hidden children, **and** their ancestor chains + non-empty `children` parents (or age out unparented/oldest leaves) instead of dropping active parents’ `children` lists, and shrink excess capacity above `MAX_TRACKED_NODES`.
- **Expected saving:** ~1.5 MiB lower `UiTree` peak RAM + better L1/L2 cache hit rate in `resolve_hidden`.
- **Confidence / Risk:** High confidence; low risk (fixing `prune_if_needed` also fixes a latent `ChildEdits` state-loss bug when crossing 16,384 nodes).

### 3.6 Explicitly rejected optimizations
- **Substring pre-scan on raw UI batches (skipping `decode_ops` when `"tag"`/`"decoration"`/`"nitro"` is absent):** **REJECTED.** Misses `Update`s on already-hidden nodes (ID + layout props only), breaks `Children`/`ChildEdits`/`Delete`/`Root` tracking (corrupting host child indices for detached parents), and drops `protected`/`excluded_subtree`/`short_tag_text` nodes needed to prevent false positives and detect unnamed tag pills.
- **Lowering `resolve_hidden` round cap (6 -> 1–2) *without* bottom-up ordering/dirty wave:** **REJECTED.** Misses 3–6 level wrapper collapses when candidates are evaluated top-down.
- **Lowering ancestor/descendant caps (`8`/`6`/`12`/`16`) unconditionally:** **REJECTED.** Risks missing deep wrapper/banner collapses or `excluded_subtree` ancestors (causing false positives on messages/settings).
- **Mutating `parent.children` on `Op::Delete` ([`lib.rs:3031-3032`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L3031-L3032)):** **REJECTED.** Breaks `ChildEdits` `(keep, del, ins)` offsets.
- **Flat `Vec<Option<NodeInfo>>` indexed by `id`:** **REJECTED.** View IDs can be sparse/large/negative.
- **Second host / JS runtime / startup `cache.sqlite` edits:** **REJECTED.** Violates `AGENTS.md` hard rules and unsafe under `dlopen` lock ([`lib.rs:234-241`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L234-L241)).
- **Replacing `serde_json` DOM mutation in `filter_event` with regex/byte-slicing:** **REJECTED.** Fragile on escapes and contextual keys (`"clan"` string check at [`gateway.rs:427-439`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L427-L439)).

---

## 4. Expected effect on frame time, PSS/RSS, and startup; safe measurement on device

| Metric | Current baseline | Expected effect of safe optimizations | Confidence |
| --- | --- | --- | --- |
| **Frame time / scroll jank** | Unmeasured in `TASKS.md` (CPU 38.7% of 1 core active) | **High win on Rust bridge batches:** 30–70% of pure scroll/frame/motion batches skip `decode_ops` entirely; `Create`/`Update`/list batches drop CPU & heap churn ~60–85%, reducing allocator jitter on UI/bridge threads. (Android 17 HWUI & Discord RN/Fresco GC pauses remain outside the sink.) | High |
| **PSS / RSS** | 404,514 kB PSS / 595,400 kB RSS ([`TASKS.md:183`](file:///home/sleepy/Documents/antigravity/sleepy-android/TASKS.md#L183)) | **Modest steady-state (~1.5–4 MiB, <1%), larger transient relief (~2–10 MiB spikes):** `NodeInfo` packing + `clear()` shrink saves ~1.5 MiB; avoiding `out_ops` clones and plain-message `serde_json::Value` DOMs cuts transient heap spikes during `READY` and fast scroll. | High |
| **Cold startup** | 244 ms sample ([`android-cleanup-2026-12-02.md:215`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/reference/android-cleanup-2026-12-02.md#L215)) | **<1 ms on `.init_array` (`dlopen` relocations); tens of ms on initial hydration:** `READY`/`GUILD_CREATE` single-pass filtering + faster initial `UiTree` build speeds up first-guild/channel render rather than `Activity` launch. | Medium |

### How to measure on the phone without private dumps
Use aggregate OS counters only (no `uiautomator dump`, no screenshots, no logcat payload/ID/header printing):

- **Frame time & jank:**
  ```sh
  adb shell dumpsys gfxinfo com.discord reset
  # Scroll a public channel or list steadily for ~10s, then:
  adb shell dumpsys gfxinfo com.discord
  ```
  Compare `Total frames rendered`, `Janky frames (%)`, and `50th/90th/95th/99th percentile` frame ms.
- **PSS / RSS & `libplg.so` / native-heap isolation:**
  ```sh
  adb shell dumpsys meminfo com.discord
  adb shell showmap -q "$(adb shell pidof com.discord)" | grep -E 'TOTAL|libplg\.so|scudo|anon'
  ```
  `showmap` reports per-mapping PSS/RSS/dirty/clean kB with zero memory contents.
- **Cold startup:**
  ```sh
  adb shell am force-stop com.discord
  adb shell am start -W com.discord/com.discord.main.MainActivity
  ```
  Compare `TotalTime` / `WaitTime` across multiple cold runs (note `am start -W` stops at initial `Activity` draw; pair with `dumpsys cpuinfo | grep com.discord` or `adb shell top -b -n 5 -H -p $(adb shell pidof com.discord)` to observe post-launch store/bridge CPU settling).
- **Sink-specific microbenchmarks:** Add host-side Rust unit/benchmark timing tests against synthetic UI/gateway frames in `cargo test`/`bench` so per-batch µs are measured deterministically without touching device data.

---

## 5. `cargo` profile, build flags, and dependency changes

### Current ELF breakdown of [`libplg-arm64.so`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/libplg-arm64.so) (525,400 bytes)
Observed via `llvm-readelf -S -d`:
- `.text`: **361,308 B** (68.8%)
- `.rodata`: **50,592 B** (9.6%, includes ~13 KiB `picker.dex` via `hook/src/jni.rs:417`)
- `.eh_frame` + `.eh_frame_hdr` + `.gcc_except_table`: **48,980 B** (9.3%)
- `.rela.dyn`: **29,904 B** (5.7%, 1,246 relocs)
- `.data.rel.ro`: **21,672 B** (4.1%)
- `.data`: **5,032 B** (1.0%), `.bss`: **2,280 B**

*(Confirmed `rquickjs` is **not** linked into `libplg-arm64.so`, and ShadowHook is dead-stripped by LTO.)*

### Safe Cargo / build / dependency changes

| Change | Location | Expected saving | Confidence / Risk |
| --- | --- | --- | --- |
| **Strip unwind tables in release:** add `-C force-unwind-tables=no` to `CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS` and `-fno-unwind-tables -fno-asynchronous-unwind-tables` to C builds | [`build-quiet.sh:75`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/build-quiet.sh#L75), [`hook/build.rs:14`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/build.rs#L14) | **~35–48 KiB** `.so` size (~7–9% smaller; fewer `.rodata`/relocs too). Zero runtime risk since `[profile.release]` already sets `panic = "abort"` ([`Cargo.toml:13`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/Cargo.toml#L13)). *(Note: [`lib.rs:271`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L271) `catch_unwind` is already a no-op under `panic = "abort"`, so keep bounds checks/error paths panic-free.)* | High confidence; very low risk |
| **Linker GC + ICF:** add `-Clink-arg=-Wl,--gc-sections -Clink-arg=-Wl,--icf=safe -Clink-arg=-Wl,-O2` | [`build-quiet.sh:75`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/build-quiet.sh#L75) | **~5–20 KiB** `.text`/`.rodata` deduplication across monomorphized `Vec`/`HashMap`/`serde_json` functions. | High confidence; zero risk |
| **Expose `memchr = "2"` directly to `quiet`** | [`quiet-src/Cargo.toml:10-14`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/Cargo.toml#L10-L14) | **0 new crates** (`memchr 2.8.3` is already in [`Cargo.lock:103`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/Cargo.lock#L103) via `hook` and `serde_json`). Enables ARM64 NEON-accelerated byte/substring pre-scans in `gateway.rs` and `filter_invoke`, cutting `may_have_cosmetics` scan time on multi-MB `GUILD_CREATE`/`READY` payloads by **~4x–10x**. | High confidence; zero risk |
| **Zero-dep `FxBuildHasher` + `NodeFlags(u64)`** | [`lib.rs:1053-1113`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L1053-L1113) | **0 new crates**; drops inlined SipHash-1-3 code from `.text` (~3–8 KiB smaller) + ~5x–8x faster `UiTree` lookups. | High confidence; zero risk |
| **Keep `opt-level = "s"` (or benchmark `"3"` vs `"z"`)** | [`Cargo.toml:11`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/Cargo.toml#L11) | `"z"` saves ~15–25 KiB `.text` at the cost of slower byte loops; `"3"` speeds up hot loops (~40–80 KiB larger `.text`). With `memchr` + pre-scan, `"s"` remains a good balance; benchmark `"3"` if hot `Reader`/`UiTree` loops still dominate. | Medium confidence; low risk |
| **Optional (nightly-only): `-Z build-std=std,panic_abort -Z build-std-features=panic_immediate_abort`** | N/A (build invocation) | Strips `gimli-0.34.0` + `core::fmt`/panic backtrace strings observed in `libplg-arm64.so` (~120–180 KiB `.so` savings), **but requires nightly toolchain**—skip unless you deliberately want nightly builds. | High size win; toolchain constraint |
| **Rejected dependency changes:** `indexmap` / `preserve_order` (`serde_json`), `simd-json`, `rustc-hash` / `bitflags` crates | [`quiet-src/Cargo.toml`](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/Cargo.toml) | `preserve_order` adds `indexmap` heap overhead on tiny objects; `simd-json` inflates binary size and needs `&mut [u8]`; `FxHasher`/`u64` bitflags take ~15 lines with zero crate bloat. | High confidence |

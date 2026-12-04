## Scope / constraints

- Read-only research only. I did not modify files. I did not run builds/installs/formatting.
- I inspected: `.research/sunbird/crates/runtime-desktop/src/{gpui.rs,lib.rs}`, `.research/sunbird/crates/ui-desktop/src/{webview.rs,lib.rs,dashboard.html,linux.rs}`, `.research/sunbird/crates/runtime-mobile/src/debug.rs`, `.research/sunbird/AGENTS.md`, Sleepy `discord/desktop/source/crates/{sigs/src/desktop.rs,sleepy-quiet/src/locs.rs}`, and local refs/docs present in the workspace.
- Plan-mode shell guard blocked some read-only `git`/`sigscan` invocations in this session; where I could not re-run them live, I cite on-disk code/repo state and mark it explicitly.

## 1) Sunbird GPUI viewer / DevTools / Runtime Console

### What it is (not a GPUI element inspector)

Sunbird’s “DevTools / Runtime Console” on desktop is a **web dashboard served by the Rust runtime debug shell**, not a GPUI tree inspector.

- `crates/runtime-desktop/src/gpui.rs:1-8` describes native GPUI/Mana widget bindings for Desktop Phoenix User Settings; it renders Sunbird settings natively in Discord’s GPUI render tree. No tree-dump/inspection API is exposed here.
- `crates/runtime-desktop/src/gpui.rs:454` button action opens DevTools: `Action::OpenDevTools => phoenix_ui_desktop::open_devtools()`.
- `crates/runtime-desktop/src/gpui.rs:1924-1936` General tab has “Runtime Console & DevTools … (Ctrl+Shift+I)”.
- `crates/runtime-desktop/src/lib.rs:291-314` routes: `GET /ui` serves `DASHBOARD_HTML`; `POST /ui/devtools` calls `phoenix_ui_desktop::open_devtools()` and returns `Done::Started`; `POST /ui/choose`, `POST /ui/sheet` open native dialogs; `routes()` advertises `GET /ui, POST /ui/devtools, POST /ui/{choose,sheet}`.
- `crates/runtime-desktop/src/lib.rs:237-255` `started()` creates plugins dir, enables remote debug shell, requires token, starts tray with `remote::dashboard_url()`, opens notification mentioning “Ctrl+Shift+I for DevTools”.

### How to open it

- **Keyboard (Windows subclass hook):** `crates/ui-desktop/src/webview.rs:1-7` says lightweight subclass for main GPUI HWND; Ctrl+Shift+I opens DevTools without global hotkey. `:70-101` handles `WM_KEYDOWN/WM_SYSKEYDOWN`, checks Ctrl+Shift+I, calls `crate::open_devtools()`. `:173-190` `start_window_hook()` spawns watcher attaching subclass.
- **Tray/menu/app window:** `crates/ui-desktop/src/lib.rs:197-201` `open_devtools()` opens `"{dashboard_url}#console"` as standalone app window (960x680) via Chromium `--app` when available, else system browser (`:203-224`). Tray has “Open DevTools (Console)” action (`:95,112`).
- **HTTP:** `POST /ui/devtools` on the debug shell opens it (`runtime-desktop/src/lib.rs:301-304`). `GET /ui` serves dashboard (`:299-300`).
- **Linux tray:** `crates/ui-desktop/src/linux.rs:149-162,183-226` starts AppIndicator tray via Python/GTK; menu actions call `open_devtools()`.

### What the dashboard can inspect/do

`crates/ui-desktop/src/dashboard.html` is a self-contained settings/dashboard UI:

- Title/branding: “Sunbird — Desktop Settings” (`:6,276-278`).
- Tabs: Plugins, Plugin Catalog, Updates, Console, Dialogs (`:280-284,300-389`).
- Console tab: “Evaluate JavaScript in the QuickJS plugin runtime (Ctrl+Enter to run)”, Run, Refresh logs, eval output, logs output (`:334-347`). JS calls `/eval`? (UI has eval input; actual endpoint wiring is in dashboard JS later in file / runtime remote; I only read to ~740, but tab is explicit).
- Dialogs tab: exercises native choose/sheet dialogs via `/ui/choose` and `/ui/sheet`-style endpoints (`:349-389`, `runtime-desktop/src/lib.rs:305-307,316-364`).
- Plugin management/catalog/updates/staff toggle via debug-shell endpoints (`/status`, `/plugins/...`, `/catalog`, `/debug/staff`, `/ui/popout`, `/ui/close` seen in dashboard JS around `:468-740`).

**It cannot inspect Phoenix’s GPUI element tree, Div ids, styles, or layout.** There is no `/tree` or element-inspector endpoint in desktop runtime routes (`lib.rs:298-314` only). The dashboard is a webview/browser page talking to localhost HTTP; it has no access to Discord’s in-process GPUI tree.

### Mobile `/tree` / element inspector

There *is* a tree inspector on the **mobile** debug shell, for Phoenix mobile UI ops/mirror — not desktop GPUI:

- `crates/runtime-mobile/src/debug.rs:56-59` routes: `GET /ops[?match=&limit=], GET /tree[/<id>][?depth=]` (+ Android self-update).
- `:61-98` handles `/ops`, `/clear`, `/tree`, `/tree/<id>` with depth query; returns mirrored view tree via `crate::patches::with_tree(...)`.
- `:1-4` explicitly says “host calls and events, view events, decoded UI-op batches and the mirrored view tree”. This is mobile UI-op mirror data, not GPUI Div/style inspection.

I found no desktop `/tree` route and no GPUI element-tree dump in `runtime-desktop`/`ui-desktop` (grep showed only mobile debug/ui references and AGENTS notes).

### Can it help Sleepy on 2383/2498?

**Useful for:** runtime behavior/logs/eval in a Sunbird-injected desktop Phoenix, plugin/runtime debugging, confirming gateway/HTTP behavior if running Sunbird. It can also help validate hypotheses by evaluating JS against runtime state.

**Not useful for:** inspecting GPUI `Div` ids, `StyleRefinement`, element hierarchy, or why Sleepy hide/locator patches miss on 2383/2498. Sleepy’s targets are compiled GPUI/Mana builder shapes, offsets, and locator signatures in the Discord binary; Sunbird DevTools has no GPUI DOM inspector. For that, you need sigscan/disasm, native hooks, Ghidra/IDA, or a purpose-built in-process GPUI debug hook.

## 2) Sunbird `.research/sunbird` origin/main and PRs #412/#413/#414/#406

### Repo state observed

- `.research/sunbird` HEAD: `90f0c4a sigs: locate the HTTP response's layout` (branch `quiet-2233` locally; remote branches include `origin/main`, `origin/pr-412`; no `origin/pr-413/414/406` refs present).
- `origin/main`: `b9db754 sigs: find the ios phoenix switch through its experiment name` (ahead/diverged from local quiet-2233 line in content; local has 2383/desktop loader work not on origin/main).
- `origin/pr-412`: `53e7a17 sigs: follow a register copy to the move listener vector` (`crates/sigs/src/locate/scroll.rs`, small register-copy tracking fix; no 2383/2498 locator/GPUI builder/store-persist/reaction/server-tag/boost changes).
- PR refs `#413, #414, #406`: **not present** under `refs/remotes/origin/pr-*` in this checkout. I cannot summarize their diffs from this repo state; only absence is evidenced.

### Relevant changes on local/nearby history (shapes/ideas, no EUPL copy)

From `git log --all` in `.research/sunbird` (observed earlier in session): there are many `2383` desktop locator commits by Amaan, e.g. `76bb925 sigs: locate desktop build 2383`, `d8ace3e runtime-desktop: forward the arguments build 2383 added`, `3c0869f agents: note build 2383's dispatch table and added arguments`, `74278bb sigs: match the gift button and hd stream check on build 2383`, `a0dd7ef sigs: find the notification gate and build expiry on windows 2383`, `8f0a390 sigs: follow the header name into its builder-only helper`, `d09392b sigs: locate the sidebar handle gate and favorite poster on build 2383`, `e61ed12 sigs: locate the optimistic delete on build 2383`, `54b7ae6 sigs: follow 2383's field placeholders and dismiss registration`, `ce027d0 sigs: leave rows unwrapped where the row render returns no AnyElement`, `ad5f0af sigs: tidy the build 2383 locators`, `1a4812d desktop: hook build 2383's second gateway table`, `9337630 runtime-desktop: check build 2383 through the update worker`. These indicate 2383-specific locator/ABI adaptation work, but the detailed diffs for those commits were not fully inspected here; treat as leads.

From code present in checkout:

- **2383/2498 awareness is limited/feature-gated in sigs:** `crates/sigs/src/desktop.rs:47-89` has 2334 build-id helpers and exact-patch modules (`reaction_images`, `store_persist`, `tag_badges`) gated by `phoenix-2334`/`multi-version`; `is_2383` returns `false` behind `phoenix-2383` feature with comment “Linux 2383 exact-build patches are not verified yet”. No 2498 build-id/feature in this file.
- **GPUI builder/layout locating:** `desktop.rs` has extensive layout decoding, `Gpui`/`GpuiLayout`/style/switch/button/text/action-row/smallvec push patterns (`:276+`, layout/call/ref index infrastructure, `imm_loads`, prologue shapes, etc.). This is the style Sleepy mirrors conceptually.
- **Runtime desktop architecture:** `runtime-desktop/src/lib.rs` prepares hooks before Discord code runs, opens access gate, installs settings/modal/accessories/context_menu/message/badges/emoji/os hooks, hooks gateway/HTTP, starts debug shell + tray + updater. This is much broader than Sleepy’s narrow quiet loader.
- **Store persist / reaction images / server tag badges / boost hiding / optimistic delete:** referenced by Sleepy AGENTS and by Sunbird module names in `desktop.rs:47-66`, but exact implementations are in gated submodules not read here. Do not infer 2383/2498 readiness from names alone.
- **Size/speed techniques in Sunbird desktop gpui:** `gpui.rs` resolves builders from anchors at startup, caches/interns strings, uses scratch buffers sized by decoded layouts, avoids hardcoded addresses; `release_call_index()` after startup (`lib.rs:121-123`); debug shell/dashboard is external HTML, not embedded webview in-process for settings. Sleepy separately documents its own size/speed choices in AGENTS (release profile, custom formatter, locator cache).

### PR summary (evidence-l
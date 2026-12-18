# Desktop target port, December 18, 2026

The canary manifest serves Phoenix 2.0.101984 (`linux-x64-canary-20261218090625`,
commit `9ff82b1`). The download from
`https://canary.dl2.discordapp.net/distro/phoenix/canary/linux/x64/2.0.101984/full.distro`
is 353,768,508 bytes, SHA-256
`be80263fa8cd5138bfd7add12ad1994cda734fec4b620dc6a987e664de1d49e8`. The
extracted binary is 462,960,816 bytes, SHA-256
`c3e0979d41b7bf539ad9876ecb49f178818fa1a07e31873cc0256c87085d5a9a`, Build ID
`2f27bd7b235400878599857b2c03cef9f2f88177`, version
`0.1.0-dev.20261218090625.g9ff82b1`. `discord/build/desktop` holds the current
extracted tree; the generic `desktop` target comes from `discord/desktop/target.conf`.

The previous `desktop-101729` tree stays on disk until the running client
(pid 2578, started 09:43) restarts, because it still maps that tree. Older
101978, 101605, 101441, 101368, 101081, 2498 and 100825 recipes remain removed.

## Ported recipes

- The target build ID is `2f27bd7b235400878599857b2c03cef9f2f88177`; `locs::VERSION`
  is 35; the Cargo feature is `desktop`.
- GPUI recipe: `Div::new` `0x1674_9d00` (364 bytes), `Div::flex` `0x1678_ea80`,
  `Div::flex_col` `0x1678_eda0`, `Div::style_mut` `0x1676_eae0`,
  `Div::child` `0x165e_f930`, `Div::into_any_element` `0x1678_ef30`,
  `TextBlock::new` `0x1173_618b` (452 bytes) with its caller GOT slot
  `0x1b59_4960`, `Switch::new` `0x1282_2f1a` (400 bytes), `Switch::into_div`
  `0x0afe_ed21` (210 bytes), `alloc_or_oom` `0x0fb9_1855` (95 bytes), the
  caller `Location` `lea` at `0x0aff_b868` / `0x1ab7_0430`, and the
  `Div::new` call at `0x0aff_b874`.
- `channel_fix.rs`: `VOICE_UPDATE` `0x0eec_8311..0x0eec_99fe`, sites
  `0x0eec_853c` (`0f 84 6d 0d 00 00` -> `90 e9 6d 0d 00 00`) and
  `0x0eec_92ab` (`74 77` -> `eb 77`); visibility helper
  `0x0d9d_5fa6..0x0d9d_6174`, site `0x0d9d_6094` (`74 1f` -> `90 90`).
- `mute_scroll.rs`: renderer `0x1501_af30..0x1502_2223`, event handler
  `0x14f5_3c20..0x14f5_4a66`, gate `0x1501_f9ee`, activate reveal
  `0x14f5_40d7`, hover reveal `0x14f5_45c8`, ContextMenuView host
  `0x14e1_57a0..0x14e1_9537`, attach `0x14e1_65a5` (field `+0x360`), and the
  no-target skip `0x1502_02e7` (`eb 20` -> `eb 36`, target `0x1502_031f`).
- `boost_badge.rs`: Favorites header `0x1005_e59c..0x1005_f9f8` site
  `0x1005_eabf` (`48 0f 42 c1` -> `31 c0 90 90`), sidebar badge
  `0x122b_3a0f..0x122b_4b02` site `0x122b_3aec` (`48 0f 42 f1` ->
  `48 31 f6 90`), tooltip `0x0c8f_d1e4..0x0c8f_d2fc` site `0x0c8f_d222`.
- `boost_goal.rs`: selector `0x1639_e7a0..0x1639_e91d`, GOT `0x1b6c_4378`.
- `boost_header.rs`: `0x11da_c396..0x11da_cb54`, site `0x11da_c85e`
  (`75 71` -> `eb 71`).
- `server_menu.rs`: predicate `0x11d8_29ca..0x11d8_29fe`, list builder
  `0x1002_da13..0x1002_eff4`, GOT `0x1b6c_6f40`, boost anchor
  `0x1002_de7b`, item drop `0x0ff7_fa76..0x0ff7_fad2` (unit return
  `0x0ff7_fa97`), tag item drop `0x0ff7_9ddf..0x0ff7_9e31`.
- `profile_dividers.rs`: account menu `FlatMap::next` `0x0bd0_fb05..0x0bd0_ff2b`,
  count anchor `0x0bd0_fbd8`, branch `0x0bd0_fc0a`, none `0x0bd0_fca8`,
  caller anchor `0x0baf_93ef`, init anchor `0x0bbb_ae67`.
- `divhide.rs` profile divider component: start `0x0bce_7d11`, site
  `0x0bce_7dbb`, exit `0x0bce_7ee8`.
- Store persist: runtime `0x17cb_8d90`, timers `0x17cb_9158`, SQLite options
  `0x1880_3210`.
- Tag badges (`crates/sigs/src/desktop/tag_badges/linux.rs`, all 12):

| Surface | Function | Site | Destination |
| --- | --- | --- | --- |
| Friends | `0x1211ea25..0x12123aef` | `0x12120f2c` | `0x1212106b` |
| Tag list detail | `0x0f087ad8..0x0f087f38` | `0x0f087bb1` | `0x0f087eb9` |
| DM row | `0x0bdbb29a..0x0bdc1075` | `0x0bdbe93f` | `0x0bdbeacb` |
| DM header | `0x0bdb7047..0x0bdb72ed` | `0x0bdb705d` | `0x0bdb708f` |
| User tag record | `0x16494363..0x16494a2c` | `0x1649482c` | `0x16494849` |
| ClanTag render | `0x0c738873..0x0c738a74` | `0x0c738891` | `0x0c738989` |
| Message badge | `0x0c8167a8..0x0c81a391` | `0x0c818aaa` | `0x0c818c57` |
| Message preview | `0x0c8167a8..0x0c81a391` | `0x0c818091` | `0x0c818202` |
| Reply preview tag | `0x110f2281..0x110f4f90` | `0x110f3559` | `0x110f3866` |
| Reply tag resolve | `0x19fdc6d0..0x19fdc79a` | `0x19fdc6e0` | `0x19fdc6f1` |
| Native message tag | `0x110fa9cc..0x110fab3c` | `0x110fa9f2` | `0x110faa68` |
| Native message tag slot | `0x11286128..0x1128665f` | `0x1128640a` | `0x11286447` |

The access gate reads the four `[state+0x158] == 3` checks (`83 BE 58 01 00
00 03 75`), verifies the shared evaluator entry head (`41 56 53 48 83 EC 38`)
and copies `mov al,2; ret` over it. The settings page uses the forms label
helper at `TextBlock::new` (`0x1173_618b`, GOT slot `0x1b59_4960`); the
composer gift locator still reports `gift button stores no Some` and leaves the
button stock.

## Artifacts

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `desktop/native/libphoenix.so` | 884,712 | `7782f26785587b74b7bdd3a02124c60b348f51c77acd5bb8f90269628936e6ef` |
| `desktop/native/quiet-locators.json` | 31,604 | `1555eda06b1d31120d8e4ae9d5bbd93b742a43a049fdbf27e0112f63fa875c50` |
| `desktop/arch/discord-phoenix-0.1.0.101984-1-x86_64.pkg.tar.zst` | 382,925,716 | `2a25fa3857ed4d60be48910f33b878632ffd7d0d915dfa891d0874c8103da251` |

The seed is keyed to
`35:desktop:66e88c38f9c81158:462960816:15064391166675235997`, 31,604 bytes, 19
entries: 14 validated locators, four scan arrays, and the expected
`composer_gift` error. A cold sandbox scan found 19 locators in 1.08 s; a
seeded warm start reused all 19 locators in 3.38 ms and prepared in 3.67 ms. The rootless `~/.local` install is
refreshed. The Arch package was installed with `sudo pacman -U`:
`pacman -Q discord-phoenix` reports `discord-phoenix 0.1.0.101984-1`, and
`/usr/lib/discord-phoenix/libphoenix.so` and `quiet-locators.json` match the
artifacts above. The running client (pid 2578) still maps the old
`desktop-101729` tree until it is restarted outside a voice call.

## Validation

- `cargo test -p sleepy-quiet`: 125 passed, 1 ignored.
- Full file-bench against 101984: 133 passed, 1 ignored.
- `cargo test --release -p phoenix-hook -p phoenix-sigs`: 14 passed.
- Strict Clippy passes for `sleepy-quiet`, `phoenix-sigs` and `sigscan`;
  `cargo audit --no-fetch` reports no vulnerabilities.
- `build.sh` succeeds; `./check-fixture.sh` accepts the 101984 fixture with
  exactly the five known misses (Wayland frame, message body, message context
  menu, native text fields, emoji check) and required locators `ok`.
- `check-upgrade.sh`, `test_launcher.py` (14 tests) and `test_quietctl.py` (20
  tests) pass.
- `SLEEPY_LOG_PATH` sandbox starts install every runtime hook; live
  verification needs a restart outside a voice call.

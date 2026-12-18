#!/usr/bin/env bash
# Full desktop upgrade regression gate for the current Phoenix build.
# Usage: check-upgrade.sh [path-to-discord-phoenix]
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
BIN="${1:-../../build/desktop/root/usr/bin/discord-phoenix}"
[ -x "$BIN" ] || { echo "missing Discord binary: $BIN" >&2; exit 1; }
./check-fixture.sh "$BIN"
SLEEPY_LOCATOR_BENCH="$(readlink -f "$BIN")" \
  cargo test --locked --release -p sleepy-quiet --features file-bench -- \
  ui_patch:: channel_fix:: mute_scroll:: server_menu:: boost_goal:: boost_header:: \
  boost_badge:: profile_dividers:: tag_badges:: locs::
cargo test --locked -p sleepy-quiet
cargo clippy --locked -p sleepy-quiet --all-targets -- -D warnings
python3 ../tests/test_launcher.py
echo "[check-upgrade] desktop gates passed"

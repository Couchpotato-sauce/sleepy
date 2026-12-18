#!/usr/bin/env bash
# Full desktop upgrade regression gate for the current Phoenix build.
# Usage: check-upgrade.sh [path-to-discord-phoenix]
set -uo pipefail
cd "$(dirname "$(readlink -f "$0")")"
BIN="${1:-../../build/desktop/root/usr/bin/discord-phoenix}"
[ -x "$BIN" ] || { echo "missing Discord binary: $BIN" >&2; exit 1; }
BIN="$(readlink -f "$BIN")"
fail=0
run() {
  local label="$1"
  shift
  echo "=== $label"
  if "$@"; then
    echo "[ok] $label"
  else
    echo "[FAIL] $label"
    fail=1
  fi
}

run "sigscan build" cargo build --locked --release -p sigscan
run "fixture locators" ./check-fixture.sh "$BIN"
run "sleepy-quiet unit tests" cargo test --locked -p sleepy-quiet
run "sleepy-quiet file-bench tests" env SLEEPY_LOCATOR_BENCH="$BIN" \
  cargo test --locked --release -p sleepy-quiet --features file-bench
run "sleepy-quiet clippy" cargo clippy --locked -p sleepy-quiet --all-targets -- -D warnings
run "desktop feature check" cargo check --locked -p sleepy-quiet --no-default-features --features desktop
run "phoenix-hook clippy" cargo clippy --locked -p phoenix-hook --all-targets -- -D warnings
run "hook and sigs tests" cargo test --locked --release -p phoenix-hook -p phoenix-sigs
run "phoenix-sigs and sigscan clippy" cargo clippy --locked --release -p phoenix-sigs -p sigscan -- -D warnings
run "cargo audit" cargo audit --no-fetch
run "launcher tests" python3 -I -B ../tests/test_launcher.py
run "settings helper tests" python3 -I -B ../tests/test_quietctl.py
run "harness coverage tests" python3 -I -B ../tests/test_harness.py

if [ "$fail" -ne 0 ]; then
  echo "[check-upgrade] FAILED"
  exit 1
fi
echo "[check-upgrade] desktop gates passed"

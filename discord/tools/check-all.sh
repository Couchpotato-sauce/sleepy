#!/usr/bin/env bash
# Run the Android patch, plugin and build gates in one pass.
# Usage: tools/check-all.sh [build/android]
set -uo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DISCORD="$(cd "$HERE/.." && pwd)"
VDIR="${1:-$DISCORD/build/android}"
fail=0
stage() {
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

stage "sink tests and Clippy" env SLEEPY_CHECK_ONLY=1 "$HERE/build-quiet.sh"
stage "patch, plugin and APK gates" "$HERE/check-upgrade.sh" "$VDIR"

if [ "$fail" -ne 0 ]; then
  echo "[check-all] FAILED"
  exit 1
fi
echo "[check-all] all Android patch and plugin gates passed"

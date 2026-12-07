#!/usr/bin/env bash
# Apply the full patch suite to a decoded Discord base.
#
# Usage: 02-patch.sh <version-dir>
#
# The patch scripts are idempotent, so re-running after a failed marker is safe.
set -uo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
VDIR="$(cd "${1:?usage: 02-patch.sh <version-dir>}" && pwd)"
BASE="$VDIR/decompiled/base"
PATCHES="$(cd "$HERE/../patches" && pwd)"

[ -d "$BASE" ] || { echo "no decoded base at $BASE (run 01-decode.sh first)" >&2; exit 1; }

# Optional per-build selection written by tools/patches.py. Without it the
# manifest defaults apply (and discord/options.json, if present, is used).
if [ -f "$VDIR/options.json" ]; then
  export PATCH_OPTIONS="$VDIR/options.json"
  echo "[patch] options: $PATCH_OPTIONS"
elif [ -f "$HERE/../options.json" ]; then
  export PATCH_OPTIONS="$HERE/../options.json"
  echo "[patch] options: $PATCH_OPTIONS"
else
  echo "[patch] options: manifest defaults (run tools/patches.py list)"
fi

rc=0
CORE_LOG="$VDIR/patch-core.log"
CORE_LOG_1="$VDIR/patch-core-pass1.log"
BLOCK_LOG="$VDIR/patch-blocklist.log"
PHOENIX_LOG="$VDIR/patch-phoenix.log"
FONT_LOG="$VDIR/patch-system-font.log"

echo "### core.py"
# A large target set can leave a handful of shared-body stubs deferred on the
# first pass because patch-function shrinks bodies and the cached alias map
# shifts under it. The suite is idempotent: a second pass settles those and
# reports them normally. Keep the first pass out of the failure count, but
# keep its log for diagnosis.
echo "[patch] core pass 1 (deferred targets are retried on pass 2)"
python3 -I "$PATCHES/core.py" "$BASE" > "$CORE_LOG_1" 2>&1 || true
echo "[patch] core pass 1: $(grep -c '\[OK\]' "$CORE_LOG_1" 2>/dev/null || true) applied, $(grep -c '\[FAIL\]' "$CORE_LOG_1" 2>/dev/null || true) deferred"
python3 -I "$PATCHES/core.py" "$BASE" 2>&1 | tee "$CORE_LOG" || rc=1
echo
echo "### blocklist.py"
python3 -I "$PATCHES/blocklist.py" "$BASE" 2>&1 | tee "$BLOCK_LOG" || rc=1
echo
echo "### phoenix.py"
python3 -I "$PATCHES/phoenix.py" "$BASE" 2>&1 | tee "$PHOENIX_LOG" || rc=1
echo
echo "### keychain.py"
KEYCHAIN_LOG="$VDIR/patch-keychain.log"
python3 -I "$PATCHES/keychain.py" "$BASE" 2>&1 | tee "$KEYCHAIN_LOG" || rc=1
echo
echo "### libapp-gate.py"
GATE_LOG="$VDIR/patch-libapp-gate.log"
python3 -I "$PATCHES/libapp-gate.py" "$BASE" 2>&1 | tee "$GATE_LOG" || rc=1
echo
echo "### native-sink.py"
SINK_LOG="$VDIR/patch-native-sink.log"
python3 -I "$PATCHES/native-sink.py" "$BASE" 2>&1 | tee "$SINK_LOG" || rc=1
echo
echo "### settings.py"
SETTINGS_LOG="$VDIR/patch-settings.log"
python3 -I "$PATCHES/settings.py" "$BASE" 2>&1 | tee "$SETTINGS_LOG" || rc=1
echo
echo "### system-font.py"
python3 -I "$PATCHES/system-font.py" "$BASE" 2>&1 | tee "$FONT_LOG" || rc=1
echo

count_token() {
  token=$1
  shift
  cat "$@" 2>/dev/null | grep -c "\[$token\]"
}
okn=$(count_token OK "$CORE_LOG" "$BLOCK_LOG" "$PHOENIX_LOG" "$KEYCHAIN_LOG" "$GATE_LOG" "$SINK_LOG" "$SETTINGS_LOG" "$FONT_LOG")
skipn=$(count_token SKIP "$CORE_LOG" "$BLOCK_LOG" "$PHOENIX_LOG" "$KEYCHAIN_LOG" "$GATE_LOG" "$SINK_LOG" "$SETTINGS_LOG" "$FONT_LOG")
failn=$(count_token FAIL "$CORE_LOG" "$BLOCK_LOG" "$PHOENIX_LOG" "$KEYCHAIN_LOG" "$GATE_LOG" "$SINK_LOG" "$SETTINGS_LOG" "$FONT_LOG")
echo "[patch] summary: $okn applied, $skipn skipped, $failn failed"
echo "[patch] logs: $CORE_LOG, $BLOCK_LOG, $PHOENIX_LOG, $KEYCHAIN_LOG, $GATE_LOG, $SINK_LOG, $SETTINGS_LOG, $FONT_LOG"
echo "[patch] first-pass log: $CORE_LOG_1"

if [ "$rc" -ne 0 ] || [ "$failn" -gt 0 ]; then
  echo "[patch] FINISHED WITH FAILURES - review the [FAIL]/[SKIP] lines above"
  exit 1
fi
echo "[patch] all patch scripts applied cleanly"
exit 0

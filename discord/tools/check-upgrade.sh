#!/usr/bin/env bash
# Fail the Android target validation if a patch or telemetry invariant regressed.
# Usage: tools/check-upgrade.sh [build/android]
set -uo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DISCORD="$(cd "$HERE/.." && pwd)"
VDIR="$(cd "${1:-$DISCORD/build/android}" && pwd)"
BASE="$VDIR/decompiled/base"

fail=0
if ! python3 -I -B "$HERE/test_telemetry_strings.py" "$BASE"; then
  fail=1
fi
if ! python3 -I -B "$HERE/test_patch_suite.py" "$VDIR"; then
  fail=1
fi
require_log() {
  local file="$1" pattern="$2" label="$3"
  if [ ! -f "$file" ]; then
    echo "[FAIL] missing log: $file ($label)"
    fail=1
  elif ! grep -Eq "$pattern" "$file"; then
    echo "[FAIL] $label: $file does not match /$pattern/"
    fail=1
  fi
}
logs="$VDIR/patch-core.log $VDIR/patch-blocklist.log $VDIR/patch-phoenix.log $VDIR/patch-keychain.log $VDIR/patch-libapp-gate.log $VDIR/patch-build-expiry.log $VDIR/patch-native-sink.log $VDIR/patch-settings.log $VDIR/patch-system-font.log"
for log in $logs; do
  if [ -f "$log" ] && grep -q '\[FAIL\]' "$log"; then
    echo "[FAIL] [FAIL] line in $log"
    fail=1
  fi
done
require_log "$VDIR/patch-core.log" 'CORE DONE: [0-9]+ OK, 0 FAIL' 'core patch'
require_log "$VDIR/patch-core.log" 'manifest (cleaned|unchanged)' 'manifest cleanup'
require_log "$VDIR/patch-core.log" 'RN devsupport FrameTimingsObserver listener -> no-op' 'RN devsupport FrameMetrics listener'
for getter in getClanTag getClanBadgeUrl getClanTagGuildId-qOKuAAo \
    getAvatarDecorationURL getDisplayNameStyles; do
  require_log "$VDIR/patch-core.log" "native chat cosmetic flag: ${getter}\$" "native chat ${getter}"
done
if grep -Eq 'native chat cosmetic flag: getTag(Text|Verified|Type|IconUrl|TextColor|BackgroundColor|AccessibilityLabel)' "$VDIR/patch-core.log"; then
  echo "[FAIL] generic Message.getTag* accessors must stay unpatched (APP/BOT badges)"
  fail=1
fi
require_log "$VDIR/patch-blocklist.log" 'all 4 stats interceptors' 'blocklist registrations'
require_log "$VDIR/patch-blocklist.log" 'interceptor rebuilt|already rebuilt' 'blocklist rebuild'
require_log "$VDIR/patch-phoenix.log" 'libapp\.so: external reports host' 'libapp reports host'
require_log "$VDIR/patch-phoenix.log" 'wasm_host\.so: external reports host' 'wasm host reports'
require_log "$VDIR/patch-libapp-gate.log" 'inline access grant' 'libapp access gate'
require_log "$VDIR/patch-build-expiry.log" 'libapp\.so: build expiry state (skipped|already skipped)' 'build expiry'
require_log "$VDIR/patch-native-sink.log" 'gateway anchor' 'native sink gateway'
require_log "$VDIR/patch-native-sink.log" 'DT_NEEDED libplg\.so' 'native sink injection'
require_log "$VDIR/patch-settings.log" 'classes[0-9]+\.dex' 'settings helper dex'
require_log "$VDIR/patch-system-font.log" '\[OK\] font|\[SKIP\] font: the system-font call is already present' 'system font'

found_apk=0
for APK in "$VDIR"/out/*-unsigned.apk; do
  [ -f "$APK" ] || continue
  found_apk=1
  "$HERE/check-no-js.sh" "$APK"
  python3 -I "$HERE/verify_dex.py" "$APK"
  for lib in libapp.so liblibdiscord_wasm_host.so libplg.so; do
    entry="lib/arm64-v8a/$lib"
    if ! unzip -p "$APK" "$entry" | cmp -s - "$BASE/$entry"; then
      echo "[FAIL] stale or missing $lib in $APK"
      fail=1
    fi
  done
done
if [ "$found_apk" = 0 ]; then
  echo "[FAIL] no unsigned APK in $VDIR/out"
  fail=1
fi
if [ "$fail" != 0 ]; then
  echo "[check-upgrade] FAILED"
  exit 1
fi
echo "[check-upgrade] Android target gates passed"

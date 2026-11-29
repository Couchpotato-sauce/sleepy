#!/usr/bin/env bash
# Install the built 357.6 APK on Sleepy's phone once ADB is connected.
#
# The phone's Discord is signed by a non-exportable AndroidKeyStore key. The
# unsigned build is pushed to Sleepy Signer's external files directory, signed
# there, pulled back, checked for the sleepy certificate, then installed over
# com.discord.
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DISCORD="$(cd "$HERE/.." && pwd)"
WORK="$DISCORD/build/signing.keystore"
APK="${1:-$DISCORD/dist/discord-alpha-357.6-patched-unsigned.apk}"
[ -f "$APK" ] || { echo "missing $APK" >&2; exit 1; }
command -v adb >/dev/null || { echo "adb is not on PATH" >&2; exit 1; }
adb get-state >/dev/null 2>&1 || { echo "no ADB device" >&2; exit 1; }

NAME="${NAME:-discord-alpha-357.6-patched-phone-signed.apk}"
# The name is interpolated into an `adb shell` command; keep it a plain
# filename so a quote cannot escape into the phone's shell user.
case "$NAME" in
  ''|*[!A-Za-z0-9._-]*) echo "invalid NAME: $NAME" >&2; exit 2 ;;
esac
IN="/sdcard/Android/data/dev.sleepy.app/files/discord-unsigned.apk"
OUT="/sdcard/Android/data/dev.sleepy.app/files/$NAME"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

adb push "$APK" "$IN"
adb shell am force-stop dev.sleepy.app
adb shell rm -f "$OUT"
adb shell am start -n dev.sleepy.app/.SignActivity --es input "$IN" --es output "$OUT"

echo "[phone] waiting for Sleepy Signer..."
last=0
stable=0
for attempt in $(seq 1 300); do
  # The phone can be busy with a call; a stuck adb shell must not hide the
  # signing progress.
  # Before SignActivity creates the file the shell exits non-zero; `set -e`
  # must not turn that into an early exit of the waiter.
  size=$( (timeout 10 adb shell "wc -c < '$OUT'" 2>/dev/null || true) | tr -d ' \r')
  case "$size" in ''|*[!0-9]*) size=0 ;; esac
  if [ "$size" -gt 0 ] && [ "$size" = "$last" ]; then
    stable=$((stable + 1))
    [ "$stable" -ge 10 ] && break
  else
    stable=0
  fi
  last=$size
  if [ $((attempt % 10)) -eq 0 ]; then
    echo "[phone] signing $last bytes"
  fi
  sleep 1
done
[ "$last" -gt 0 ] || {
  echo "[phone] signing did not produce $OUT" >&2
  exit 1
}

timeout 180 adb pull "$OUT" "$TMP/$NAME"
APKSIGNER=("$DISCORD/tools/jre17/bin/java" -jar "$DISCORD/tools/apksigner/apksigner.jar")
"${APKSIGNER[@]}" verify --print-certs "$TMP/$NAME" 2>/dev/null || true
CERTS="$("${APKSIGNER[@]}" verify --print-certs "$TMP/$NAME" 2>/dev/null || true)"
if ! grep -Eq 'CN=sleepy(,|$)' <<<"$CERTS"; then
  echo "[phone] signed APK is not the sleepy certificate" >&2
  exit 1
fi
adb install -r "$TMP/$NAME"
cp "$TMP/$NAME" "$DISCORD/dist/$NAME"
# The signer's external directory is readable by the signer app and ADB only,
# but a stale unsigned or signed copy there serves no purpose.
adb shell rm -f "$IN" "$OUT" >/dev/null 2>&1 || true
echo "[phone] installed $NAME"

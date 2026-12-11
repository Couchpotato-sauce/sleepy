#!/usr/bin/env bash
# Install the built 359.9 APK on Sleepy's phone once ADB is connected.
#
# The phone's Discord is signed by a non-exportable AndroidKeyStore key. The
# unsigned build is pushed to Sleepy Signer's external files directory, signed
# there, pulled back, checked for the sleepy certificate, then installed over
# com.discord.
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DISCORD="$(cd "$HERE/.." && pwd)"
WORK="$DISCORD/build/signing.keystore"
APK="${1:-$DISCORD/dist/discord-alpha-359.9-patched-unsigned.apk}"
[ -f "$APK" ] || { echo "missing $APK" >&2; exit 1; }
command -v adb >/dev/null || { echo "adb is not on PATH" >&2; exit 1; }
adb get-state >/dev/null 2>&1 || { echo "no ADB device" >&2; exit 1; }

NAME="${NAME:-discord-alpha-359.9-patched-phone-signed.apk}"
# The name is interpolated into an `adb shell` command; keep it a plain
# filename so a quote cannot escape into the phone's shell user. Never let the
# signed output overwrite the unsigned artifact in dist/.
APK_BASENAME=$(basename -- "$APK")
case "$NAME" in
  ''|*[!A-Za-z0-9._-]*) echo "invalid NAME: $NAME" >&2; exit 2 ;;
  *-unsigned.apk|"$APK_BASENAME")
    echo "[phone] refusing to write signed bytes over $APK_BASENAME" >&2
    exit 2
    ;;
esac
# Pin the input when a sidecar or an explicit digest is present.
EXPECTED_SHA=${SLEEPY_APK_SHA256:-}
if [ -z "$EXPECTED_SHA" ] && [ -f "$APK.sha256" ]; then
  EXPECTED_SHA=$(awk 'NR==1 {print $1}' "$APK.sha256")
fi
if [ -z "$EXPECTED_SHA" ]; then
  echo "[phone] no pinned APK digest; set SLEEPY_APK_SHA256 or add $APK.sha256" >&2
  exit 1
fi
ACTUAL_SHA=$(sha256sum -- "$APK" | awk '{print $1}')
echo "[phone] APK SHA-256 $ACTUAL_SHA"
if [ "$EXPECTED_SHA" != "$ACTUAL_SHA" ]; then
  echo "[phone] APK digest does not match the pinned value" >&2
  exit 1
fi
IN="/sdcard/Android/data/dev.sleepy.app/files/discord-unsigned.apk"
OUT="/sdcard/Android/data/dev.sleepy.app/files/$NAME"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# Record exactly which artifact is being signed and installed.
sha256sum -- "$APK" 2>/dev/null || true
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
    # The signer can pause for more than ten seconds between its last large
    # write and the trailing signature block. Pulling at the first short
    # plateau returns a truncated APK, so require a full half-minute.
    [ "$stable" -ge 30 ] && break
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
if ! "${APKSIGNER[@]}" verify --print-certs "$TMP/$NAME" >"$TMP/certs.txt" 2>&1; then
  echo "[phone] the signed APK failed signature verification" >&2
  exit 1
fi
CERTS=$(cat "$TMP/certs.txt")
if ! grep -Eq 'CN=sleepy(,|$)' <<<"$CERTS"; then
  echo "[phone] signed APK is not the sleepy certificate" >&2
  exit 1
fi
# Pin the signer to the phone's non-exportable key even on a fresh install.
EXPECTED_CERT=${SLEEPY_CERT_SHA256:-409d4c209f46dc4fca0692cd9f701e797370d8b1a63eba7a34987c0b3e36d8c2}
CERT_SHA=$(sed -n 's/^Signer #1 certificate SHA-256 digest: //p' "$TMP/certs.txt" | head -1)
if [ -z "$CERT_SHA" ] || [ "$CERT_SHA" != "$EXPECTED_CERT" ]; then
  echo "[phone] signed APK does not use the pinned sleepy key" >&2
  exit 1
fi
INSTALLED_PATH=$(adb shell pm path com.discord 2>/dev/null | sed -n 's/^package://p' | head -1 | tr -d '\r')
if [ -n "$INSTALLED_PATH" ]; then
  if ! adb pull "$INSTALLED_PATH" "$TMP/installed.apk" >/dev/null 2>&1 ||
     ! "${APKSIGNER[@]}" verify --print-certs "$TMP/installed.apk" >"$TMP/installed-certs.txt" 2>&1; then
    echo "[phone] could not read the installed signer certificate" >&2
    exit 1
  fi
  INSTALLED_SHA=$(sed -n 's/^Signer #1 certificate SHA-256 digest: //p' "$TMP/installed-certs.txt" | head -1)
  if [ -z "$INSTALLED_SHA" ] || [ "$CERT_SHA" != "$INSTALLED_SHA" ]; then
    echo "[phone] the signed APK uses a different key than the installed app" >&2
    exit 1
  fi
else
  echo "[phone] com.discord is not installed; the pinned sleepy key is the only pin" >&2
fi
adb install -r "$TMP/$NAME"
cp "$TMP/$NAME" "$DISCORD/dist/$NAME"
# The signer's external directory is readable by the signer app and ADB only,
# but a stale unsigned or signed copy there serves no purpose.
adb shell rm -f "$IN" "$OUT" >/dev/null 2>&1 || true
echo "[phone] installed $NAME"

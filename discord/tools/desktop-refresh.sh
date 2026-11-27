#!/usr/bin/env bash
# Rebuild the Desktop Phoenix package and verify the native loader, native
# layer, NoTrack patches and launcher. Installing still needs root; the command
# is printed.
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DISCORD="$(cd "$HERE/.." && pwd)"
ARCH="$DISCORD/desktop/arch"

cd "$ARCH"
makepkg -f --nodeps

PKG=$(ls -t discord-phoenix-*.pkg.tar.zst | head -1)
[ -n "$PKG" ] || { echo "[desktop] no package produced" >&2; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
tar --zstd -xf "$PKG" -C "$TMP"

PACKAGED=$((find "$TMP/usr/share/discord-phoenix/plugins" -maxdepth 1 -name '*.js' 2>/dev/null || true) | wc -l)
[ "$PACKAGED" = 0 ] || {
  echo "[desktop] $PACKAGED JavaScript plugins are still packaged" >&2
  exit 1
}

LOADER="$TMP/usr/lib/discord-phoenix/libphoenix.so"
[ -f "$LOADER" ] || {
  echo "[desktop] native loader is missing" >&2
  exit 1
}
strings "$LOADER" > "$TMP/loader.strings"
if grep -qiE 'quickjs|rquickjs|qjs' "$TMP/loader.strings"; then
  echo "[desktop] the loader still carries JavaScript engine strings" >&2
  exit 1
fi
grep -q 'GPUI row hide' "$TMP/loader.strings" || {
  echo "[desktop] GPUI row-removal hook is missing" >&2
  exit 1
}

[ -f "$TMP/usr/lib/discord-phoenix/layers/libsleepy_hide.so" ] || {
  echo "[desktop] native layer is missing" >&2
  exit 1
}
[ -f "$TMP/usr/lib/discord-phoenix/layers/VK_LAYER_sleepy_hide.json" ] || {
  echo "[desktop] native layer manifest is missing" >&2
  exit 1
}
grep -q 'VK_LAYER_sleepy_hide' "$TMP/usr/bin/discord-phoenix" || {
  echo "[desktop] launcher does not offer the native layer" >&2
  exit 1
}

BIN="$TMP/opt/discord-phoenix/usr/bin/discord-phoenix"
python3 -I - "$BIN" <<'PY'
import sys
data = open(sys.argv[1], 'rb').read()
if data.count(b'unresolved.invalid.invalid') != 1:
    raise SystemExit('[desktop] Sentry DSN is not patched')
if data.count(b'o64374.ingest.us.sentry.io') != 0:
    raise SystemExit('[desktop] original Sentry DSN remains')
print('[desktop] Sentry DSN patched')
PY

[ ! -e "$TMP/opt/discord-phoenix/usr/lib/discord-phoenix/discord-desktop-crash-handler" ] || {
  echo "[desktop] crash handler still packaged" >&2
  exit 1
}
sh -n "$TMP/usr/bin/discord-phoenix"
echo "[desktop] native loader, layer, NoTrack and launcher verified"
echo "[desktop] install with: sudo pacman -U $ARCH/$PKG"

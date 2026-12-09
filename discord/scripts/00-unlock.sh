#!/usr/bin/env bash
# Merge Discord's split APKs and apply phoenix-unlock's Phoenix patches.
#
# Usage: 00-unlock.sh <version-dir>
#   <version-dir>/apk/extracted/ must contain base.apk + config.*.apk.
#   Writes <version-dir>/apk/unlocked.apk, then 01-decode.sh decodes it.
#
# The unlock stage is what makes Phoenix launch on an account without Phoenix
# access and enables the staff settings. It runs before our patch suite so the
# suite edits the same APK that will be built.
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
TOOLS="$(cd "$HERE/../tools" && pwd)"
VDIR="$(cd "${1:?usage: 00-unlock.sh <version-dir>}" && pwd)"

[ -d "$VDIR/apk/extracted" ] || {
  echo "[unlock] no apk/extracted in $VDIR (download base.apk + config.*.apk first)" >&2
  exit 1
}

"$TOOLS/verify-splits.sh" "$VDIR"
echo "[unlock] phoenix-unlock"
"$TOOLS/phoenix-unlock.sh" "$VDIR"
echo "[unlock] DONE -> $VDIR/apk/unlocked.apk"

#!/bin/sh
# Verify the downloaded split APKs against a SHA256SUMS file before patching.
#
# Usage: verify-splits.sh <version-dir>
#
# The sums file is read only from the repository's downloads directory. The
# extracted tree is hostile input, so a sums file placed there must never
# decide whether the splits are trusted.
set -eu
if [ "$#" -ne 1 ]; then
  echo "usage: verify-splits.sh <version-dir>" >&2
  exit 2
fi
VDIR=$1
APK="$VDIR/apk/extracted"
[ -d "$APK" ] || {
  echo "[verify] no $APK; download the splits first" >&2
  exit 1
}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
SUMS="$ROOT/downloads/tracker-$(basename "$VDIR")/SHA256SUMS"
if [ ! -f "$SUMS" ]; then
  echo "[verify] no pinned SHA256SUMS for $(basename "$VDIR"); refusing unverified splits" >&2
  exit 1
fi
if awk '{print $2}' "$SUMS" | grep -Eq '(^/|(^|/)\.\.($|/))'; then
  echo "[verify] $SUMS names a path outside the split directory; refusing" >&2
  exit 1
fi
if ! (cd "$APK" && sha256sum --check --quiet --strict "$SUMS"); then
  echo "[verify] split APK hash mismatch; refusing to patch" >&2
  exit 1
fi
echo "[verify] splits match $(basename "$SUMS")"

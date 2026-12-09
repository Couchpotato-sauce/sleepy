#!/bin/sh
# Verify the downloaded split APKs against a SHA256SUMS file before patching.
#
# Usage: verify-splits.sh <version-dir>
#
# The sums file is read from the extracted directory or from
# downloads/tracker-<version>/SHA256SUMS in the repository root. A missing or
# mismatched file fails closed.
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
SUMS=""
for candidate in "$APK/SHA256SUMS" \
  "$ROOT/downloads/tracker-$(basename "$VDIR")/SHA256SUMS"; do
  if [ -f "$candidate" ]; then
    SUMS=$candidate
    break
  fi
done
if [ -z "$SUMS" ]; then
  echo "[verify] no SHA256SUMS for $(basename "$VDIR"); refusing unverified splits" >&2
  exit 1
fi
if ! (cd "$APK" && sha256sum --check --quiet --strict "$SUMS"); then
  echo "[verify] split APK hash mismatch; refusing to patch" >&2
  exit 1
fi
echo "[verify] splits match $(basename "$SUMS")"

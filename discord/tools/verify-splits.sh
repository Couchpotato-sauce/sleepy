#!/bin/sh
# Verify the downloaded split APKs against a SHA256SUMS file before patching.
#
# Usage: verify-splits.sh <build-dir>
#
# The sums file is read only from the repository's downloads directory. The
# extracted tree is hostile input, so a sums file placed there must never
# decide whether the splits are trusted. Only the exact files named in the
# pinned sums file may exist in the split directory, and they must be regular
# files, never symlinks.
set -eu
if [ "$#" -ne 1 ]; then
  echo "usage: verify-splits.sh <build-dir>" >&2
  exit 2
fi
VDIR=$1
APK="$VDIR/apk/extracted"
[ -d "$APK" ] || {
  echo "[verify] no $APK; download the splits first" >&2
  exit 1
}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
name=$(basename -- "$VDIR")
case "$name" in
  ''|.|..|*[!A-Za-z0-9._-]*)
    echo "[verify] unsafe build directory name: $name" >&2
    exit 1
    ;;
esac
SUMS="$ROOT/downloads/$name/SHA256SUMS"
if [ ! -f "$SUMS" ] || [ -L "$SUMS" ]; then
  echo "[verify] no pinned SHA256SUMS for $name; refusing unverified splits" >&2
  exit 1
fi
if ! awk '
  NF != 2 || length($1) != 64 || $1 !~ /^[0-9a-f]+$/ { exit 1 }
  $2 != "base.apk" && $2 !~ /^config\.[A-Za-z0-9_.-]+\.apk$/ { exit 1 }
  seen[$2]++ { exit 1 }
  END { if (NR == 0) exit 1 }
  ' "$SUMS"; then
  echo "[verify] malformed or unsafe $SUMS; refusing" >&2
  exit 1
fi
if [ -n "$(find "$APK" -mindepth 1 -maxdepth 1 ! -type f -print -quit)" ]; then
  echo "[verify] split directory contains a directory, symlink or special file" >&2
  exit 1
fi
expected=$(awk '{print $2}' "$SUMS" | LC_ALL=C sort)
actual=$(find "$APK" -mindepth 1 -maxdepth 1 -printf '%f\n' | LC_ALL=C sort)
if [ "$expected" != "$actual" ]; then
  echo "[verify] split directory does not match $SUMS; refusing unverified files" >&2
  exit 1
fi
if ! (cd "$APK" && sha256sum --check --quiet --strict "$SUMS"); then
  echo "[verify] split APK hash mismatch; refusing to patch" >&2
  exit 1
fi
echo "[verify] splits match $(basename "$SUMS")"

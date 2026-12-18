#!/usr/bin/env bash
# Decode a Discord APK bundle (base.apk + config.*.apk splits) with apktool and
# merge the splits into the base so the rebuilt APK installs as one universal app.
#
# Usage: 01-decode.sh [build-dir]
#   <build-dir> must contain apk/extracted/{base.apk,config.*.apk}
#
# Fully relocatable: resolves the toolchain relative to this script.
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
TOOLS="$(cd "$HERE/../tools" && pwd)"
VDIR="$(cd "${1:-$HERE/../build/android}" && pwd)"
APK="$VDIR/apk/extracted"
UNLOCKED="$VDIR/apk/unlocked.apk"
DC="$VDIR/decompiled"
export JAVA_HOME="$TOOLS/jre17"
export PATH="$TOOLS/bin:$JAVA_HOME/bin:$PATH"
DEBUG_FLAG="--no-debug-info"
if [ "${SLEEPY_DEBUG_INFO:-0}" = 1 ]; then
  DEBUG_FLAG=""
fi

mkdir -p "$DC"

if [ -f "$UNLOCKED" ]; then
  # phoenix-unlock already merged the splits and patched the dex and Phoenix
  # host library. Decode the result as one APK; there is nothing left to merge.
  echo "[decode] unlocked.apk (phoenix-unlock output; resources + smali)"
  timeout 3600 apktool d -f $DEBUG_FLAG -o "$DC/base" "$UNLOCKED" 2>&1 | tail -3
else
  "$TOOLS/verify-splits.sh" "$VDIR"
  echo "[decode] base.apk (resources + smali)"
  timeout 3600 apktool d -f $DEBUG_FLAG -o "$DC/base" "$APK/base.apk" 2>&1 | tail -3

  shopt -s nullglob
  for f in "$APK"/config.*.apk; do
    name="$(basename "$f" .apk)"
    echo "[decode] $name (resources only)"
    timeout 900 apktool d -f -s $DEBUG_FLAG -o "$DC/$name" "$f" 2>&1 | tail -1
  done
  shopt -u nullglob

  echo "[decode] merging splits into base"
  python3 -I "$TOOLS/merge_splits.py" "$DC/base" "$DC"
fi

echo "[decode] result:"
grep -E "versionName|versionCode" "$DC/base/apktool.yml" | sed 's/^/  /'
echo "  libs: $(find "$DC/base/lib" -name '*.so' 2>/dev/null | wc -l)"
echo "  res:  $(find "$DC/base/res" -type f 2>/dev/null | wc -l)"
echo "[decode] DONE"

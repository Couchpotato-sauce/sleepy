#!/usr/bin/env bash
# Rebuild and align an unsigned Discord APK for Sleepy Signer on the phone.
#
# Usage: 03-build.sh <version-dir> [output-name]
# Set ZIPALIGN to a recent Android SDK zipalign if it isn't discovered.
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
TOOLS="$(cd "$HERE/../tools" && pwd)"
VDIR="$(cd "${1:?usage: 03-build.sh <version-dir> [output-name]}" && pwd)"
# Derive the output name from the tree's own manifest. It used to default to a
# hardcoded "discord-346.2-alpha-patched", so a 348.5 build with no explicit
# name silently produced a file labelled 346.2 - and a mislabelled artifact is
# how a previous round of on-device verification ended up being run against the
# wrong APK. Read it, never guess it.
if [ -n "${2:-}" ]; then
  NAME="$2"
else
  VNAME="$(sed -n 's/^[[:space:]]*versionName:[[:space:]]*//p' "$VDIR/decompiled/base/apktool.yml" | head -1)"
  VNUM="${VNAME%% *}"          # "348.5 - Alpha" -> "348.5"
  case "$VNAME" in
    *Alpha*) NAME="discord-alpha-$VNUM-patched" ;;
    *)       NAME="discord-$VNUM-patched" ;;
  esac
  [ -n "$VNUM" ] || { echo "[build] cannot read versionName" >&2; exit 1; }
fi
BASE="$VDIR/decompiled/base"
OUT="$VDIR/out"
export JAVA_HOME="$TOOLS/jre17"
export PATH="$TOOLS/bin:$JAVA_HOME/bin:$PATH"

mkdir -p "$OUT"

# hermes-decomp leaves a multi-hundred-MB analysis cache next to the bundle.
# apktool will happily pack it into the APK, silently turning a 128 MB build
# into a 178 MB one. The patch suite cleans it up, but any ad-hoc
# `hermes-decomp` run after that recreates it, so guard here too.
find "$BASE/assets" -maxdepth 1 -name '*.hdcache' -delete 2>/dev/null || true

# Build cache, desktop-style. Hash every input that reaches the APK:
# - the decoded tree (tools/tree_manifest.py; excludes `build/` and
#   `libplg.so`, whose content is hashed separately),
# - the native sink the patcher wrote into the tree,
# - the settings dex compiled by patches/settings.py,
# - the output name.
# Unchanged inputs reuse the unsigned APK. A sink-only change
# replaces `lib/arm64-v8a/libplg.so` inside the existing APK instead of running
# apktool again; anything else rebuilds.
MANIFEST_TOOL="$TOOLS/tree_manifest.py"
TREE_MANIFEST="$(python3 -I "$MANIFEST_TOOL" "$BASE")"
LIB="$BASE/lib/arm64-v8a/libplg.so"
LIB_KEY="$( [ -f "$LIB" ] && sha256sum "$LIB" | cut -d' ' -f1 || echo none )"
DEX_KEY=""
for DEX in "$VDIR"/out/classes*.dex; do
  [ -f "$DEX" ] || continue
  DEX_KEY+="$(basename "$DEX"):$(sha256sum "$DEX" | cut -d' ' -f1);"
done
KEY="$(printf '%s|%s|%s|%s' "$TREE_MANIFEST" "$LIB_KEY" "$DEX_KEY" "$NAME" |
  sha256sum | cut -d' ' -f1)"
UNSIGNED="$OUT/$NAME-unsigned.apk"
UNSIGNED_HASH=""
[ -f "$UNSIGNED" ] && UNSIGNED_HASH=$(sha256sum "$UNSIGNED" | cut -d' ' -f1)

# This stamp covers only outputs aligned with the current 16 KiB layout.
UNSIGNED_STAMP="$OUT/.sleepy-unsigned-aligned"
PREVIOUS_OK=0
if [ -n "$UNSIGNED_HASH" ] && [ -f "$UNSIGNED_STAMP" ] &&
   [ "$(<"$UNSIGNED_STAMP")" = "$UNSIGNED_HASH" ]; then
  PREVIOUS_OK=1
fi
if [ "$PREVIOUS_OK" = 1 ] && [ -f "$OUT/.sleepy-key" ] &&
   [ "$(<"$OUT/.sleepy-key")" = "$KEY" ]; then
  echo "[build] inputs unchanged; reusing the unsigned APK"
  ls -l "$UNSIGNED"
  sha256sum "$UNSIGNED"
  exit 0
fi

LIB_ONLY=0
if [ "$PREVIOUS_OK" = 1 ] && [ -f "$OUT/.sleepy-tree" ] &&
   [ "$(<"$OUT/.sleepy-tree")" = "$TREE_MANIFEST" ] &&
   [ -f "$OUT/.sleepy-dex" ] && [ "$(<"$OUT/.sleepy-dex")" = "$DEX_KEY" ] &&
   [ -f "$OUT/.sleepy-lib" ] && [ "$(<"$OUT/.sleepy-lib")" != "$LIB_KEY" ] &&
   [ -f "$LIB" ]; then
  LIB_ONLY=1
fi

if [ -z "${ZIPALIGN:-}" ]; then
  ZIPALIGN="$(command -v zipalign || true)"
fi
if [ -z "$ZIPALIGN" ]; then
  ZIPALIGN="$(for sdk in "${ANDROID_SDK:-}" "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" \
    "$HOME/portable-tools/android-sdk" "$HOME/Android/Sdk"; do
    [ -n "$sdk" ] && [ -d "$sdk/build-tools" ] || continue
    find "$sdk/build-tools" -mindepth 2 -maxdepth 2 -name zipalign -executable
  done | sort -V | tail -1)"
fi
[ -x "$ZIPALIGN" ] || { echo "[build] set ZIPALIGN to an Android SDK zipalign with -P support" >&2; exit 1; }

# Keep the old artifact untouched until the rebuilt ZIP passes alignment.
WORK="$(mktemp -d "$OUT/.apk.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
REBUILT="$WORK/rebuilt.apk"

if [ "$LIB_ONLY" = 1 ]; then
  echo "[build] only libplg.so changed; replacing it in the built APK"
  python3 -I - "$UNSIGNED" "$LIB" "$REBUILT" <<'PY'
import sys
import zipfile

apk, lib, rebuilt = sys.argv[1:]
target = "lib/arm64-v8a/libplg.so"
with zipfile.ZipFile(apk) as src, zipfile.ZipFile(rebuilt, "w") as dst:
    for info in src.infolist():
        if info.filename == target:
            continue
        dst.writestr(info, src.read(info.filename))
    info = zipfile.ZipInfo(target)
    info.compress_type = zipfile.ZIP_STORED
    info.external_attr = 0o644 << 16
    with open(lib, "rb") as source:
        dst.writestr(info, source.read())
PY
else
  # apktool uses `$BASE/build/apk` as its staging tree and packs from it, but
  # it does not clean it first. Any file a patch DELETED from `res/` would come
  # back from the previous build's copy, so a changed tree must start empty.
  STAMP="$BASE/build/.sleepy-manifest"
  if [ -f "$STAMP" ] && [ "$(cat "$STAMP")" = "$TREE_MANIFEST" ]; then
    echo "[build] decoded tree unchanged; reusing apktool staging"
  else
    if [ -d "$BASE/build" ]; then
      echo "[build] decoded tree changed; clearing apktool staging"
      rm -rf "$BASE/build"
    fi
  fi

  echo "[build] apktool b $BASE"
  timeout 3600 apktool b -o "$REBUILT" "$BASE" 2>&1 | tail -8
  mkdir -p "$BASE/build"
  printf '%s\n' "$TREE_MANIFEST" > "$STAMP"

  # The settings activity is compiled outside apktool (patches/settings.py) and
  # stored uncompressed so ART can map it without unpacking. settings.py names
  # it after the tree's highest dex folder (classes5.dex on 358.7).
  for SETTINGS_DEX in "$VDIR"/out/classes*.dex; do
    [ -f "$SETTINGS_DEX" ] || continue
    DEX_NAME="$(basename "$SETTINGS_DEX")"
    echo "[build] adding $DEX_NAME"
    python3 -I - "$REBUILT" "$SETTINGS_DEX" "$DEX_NAME" <<'PY'
import sys
import zipfile

apk, dex, name = sys.argv[1:]
with open(dex, "rb") as source:
    data = source.read()
with zipfile.ZipFile(apk, "a", compression=zipfile.ZIP_STORED) as archive:
    if name in archive.namelist():
        if archive.read(name) != data:
            raise SystemExit(f"[build] {name} collides with a different dex in the APK")
        raise SystemExit(0)
    info = zipfile.ZipInfo(name)
    info.compress_type = zipfile.ZIP_STORED
    info.external_attr = 0o644 << 16
    archive.writestr(info, data)
PY
  done
fi

echo "[build] aligning unsigned APK"
ALIGN_LOG="$VDIR/build-zipalign.log"
if ! "$ZIPALIGN" -P 16 4 "$REBUILT" "$WORK/aligned.apk" >"$ALIGN_LOG" 2>&1 ||
   ! "$ZIPALIGN" -c -P 16 4 "$WORK/aligned.apk" >>"$ALIGN_LOG" 2>&1; then
  echo "[build] APK alignment failed; see $ALIGN_LOG" >&2
  exit 1
fi
mv -f "$WORK/aligned.apk" "$UNSIGNED"

printf '%s\n' "$KEY" > "$OUT/.sleepy-key"
printf '%s\n' "$TREE_MANIFEST" > "$OUT/.sleepy-tree"
printf '%s\n' "$DEX_KEY" > "$OUT/.sleepy-dex"
printf '%s\n' "$LIB_KEY" > "$OUT/.sleepy-lib"

UNSIGNED_HASH=$(sha256sum "$UNSIGNED" | cut -d' ' -f1)
printf '%s\n' "$UNSIGNED_HASH" > "$UNSIGNED_STAMP"

echo "[build] UNSIGNED OUTPUT"
ls -l "$UNSIGNED"
printf '%s  %s\n' "$UNSIGNED_HASH" "$UNSIGNED"

#!/usr/bin/env bash
# Rebuild a patched Discord APK from a decoded base and sign it.
#
# Usage: 03-build.sh <version-dir> [output-name]
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
TOOLS="$(cd "$HERE/../tools" && pwd)"
WORK="$(cd "$HERE/.." && pwd)"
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
KS="$WORK/build/signing.keystore"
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
# Unchanged inputs reuse the built and signed APK outright. A sink-only change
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
SIGNED="$OUT/$NAME-aligned-signed.apk"
UNSIGNED_HASH=""
[ -f "$UNSIGNED" ] && UNSIGNED_HASH=$(sha256sum "$UNSIGNED" | cut -d' ' -f1)

if [ -f "$OUT/.sleepy-key" ] && [ "$(cat "$OUT/.sleepy-key")" = "$KEY" ] &&
   [ -n "$UNSIGNED_HASH" ] && [ -f "$UNSIGNED" ] && [ -f "$SIGNED" ] &&
   [ -f "$OUT/.sleepy-signed" ] &&
   [ "$(cat "$OUT/.sleepy-signed")" = "$UNSIGNED_HASH" ]; then
  echo "[build] inputs unchanged; reusing the built APK"
  ls -la "$UNSIGNED" "$SIGNED"
  exit 0
fi

LIB_ONLY=0
if [ -f "$UNSIGNED" ] && [ -f "$OUT/.sleepy-tree" ] &&
   [ "$(cat "$OUT/.sleepy-tree")" = "$TREE_MANIFEST" ] &&
   [ -f "$OUT/.sleepy-dex" ] && [ "$(cat "$OUT/.sleepy-dex")" = "$DEX_KEY" ] &&
   [ -f "$OUT/.sleepy-lib" ] && [ "$(cat "$OUT/.sleepy-lib")" != "$LIB_KEY" ] &&
   [ -f "$LIB" ]; then
  LIB_ONLY=1
fi

if [ "$LIB_ONLY" = 1 ]; then
  echo "[build] only libplg.so changed; replacing it in the built APK"
  python3 -I - "$UNSIGNED" "$LIB" <<'PY'
import os
import sys
import zipfile

apk, lib = sys.argv[1], sys.argv[2]
target = "lib/arm64-v8a/libplg.so"
tmp = apk + ".tmp"
with zipfile.ZipFile(apk) as src, zipfile.ZipFile(tmp, "w") as dst:
    for info in src.infolist():
        data = src.read(info.filename)
        if info.filename == target:
            continue
        dst.writestr(info, data)
    info = zipfile.ZipInfo(target)
    info.compress_type = zipfile.ZIP_STORED
    info.external_attr = 0o644 << 16
    with open(lib, "rb") as source:
        dst.writestr(info, source.read())
os.replace(tmp, apk)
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
  timeout 3600 apktool b -o "$UNSIGNED" "$BASE" 2>&1 | tail -8
  mkdir -p "$BASE/build"
  printf '%s\n' "$TREE_MANIFEST" > "$STAMP"
  ls -la "$UNSIGNED"

  # The settings activity is compiled outside apktool (patches/settings.py) and
  # stored uncompressed so ART can map it without unpacking. settings.py names
  # it after the tree's highest dex folder (classes5.dex on 357.6).
  for SETTINGS_DEX in "$VDIR"/out/classes*.dex; do
    [ -f "$SETTINGS_DEX" ] || continue
    DEX_NAME="$(basename "$SETTINGS_DEX")"
    echo "[build] adding $DEX_NAME"
    python3 -I - "$UNSIGNED" "$SETTINGS_DEX" "$DEX_NAME" <<'PY'
import sys
import zipfile

apk, dex, name = sys.argv[1], sys.argv[2], sys.argv[3]
with zipfile.ZipFile(apk, "a", compression=zipfile.ZIP_STORED) as archive:
    if name in archive.namelist():
        print(f"[build] {name} is already in the APK; keeping the built one")
        raise SystemExit(0)
    info = zipfile.ZipInfo(name)
    info.compress_type = zipfile.ZIP_STORED
    info.external_attr = 0o644 << 16
    with open(dex, "rb") as source:
        archive.writestr(info, source.read())
PY
  done
fi

printf '%s\n' "$KEY" > "$OUT/.sleepy-key"
printf '%s\n' "$TREE_MANIFEST" > "$OUT/.sleepy-tree"
printf '%s\n' "$DEX_KEY" > "$OUT/.sleepy-dex"
printf '%s\n' "$LIB_KEY" > "$OUT/.sleepy-lib"

if [ ! -f "$KS" ]; then
  echo "[build] generating keystore"
  "$JAVA_HOME/bin/keytool" -genkeypair -v -keystore "$KS" -alias discord \
    -keyalg RSA -keysize 2048 -validity 10000 \
    -storepass discordpatch -keypass discordpatch \
    -dname "CN=Discord Patched, OU=Privacy Patch, O=Self, L=Self, ST=Self, C=US" >/dev/null
fi

echo "[build] zipalign + sign"
uber-apk-signer --apks "$UNSIGNED" \
  --ks "$KS" --ksAlias discord --ksKeyPass discordpatch --ksPass discordpatch \
  --out "$OUT" 2>&1 | tail -12
# Record which unsigned tree the signed APK came from; a failed signing must
# not let the next run reuse an older signed file. Recompute after the build,
# because the pre-build hash names the file this run replaced.
UNSIGNED_HASH=$(sha256sum "$UNSIGNED" | cut -d' ' -f1)
printf '%s\n' "$UNSIGNED_HASH" > "$OUT/.sleepy-signed"

echo "[build] OUTPUT"
ls -la "$OUT"/*.apk
sha256sum "$OUT"/*signed.apk 2>/dev/null || true

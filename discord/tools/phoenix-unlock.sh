#!/usr/bin/env bash
# Fetch the pinned phoenix-unlock checkout and run its APK patcher.
#
# phoenix-unlock is a separate project. It patches PhoenixLaunch in the dex so
# Phoenix always starts, patches the Phoenix host library's access gate and
# staff check, and merges the split APKs into one installable APK. This script
# keeps it out of the repository (it has no license file) and pins the exact
# commit the pipeline was verified against.
#
# Usage: phoenix-unlock.sh <version-dir> [extra node-build arguments]
#   <version-dir>/apk/extracted/ must hold base.apk and config.*.apk.
#   Writes <version-dir>/apk/unlocked.apk.
#
# Environment:
#   PHOENIX_ABI   arm64_v8a (the only supported ABI)
#
# Plugins are refused: this build has no JavaScript host and no .js bundles.
set -euo pipefail

HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
TOOLS="$HERE"
DEST="$TOOLS/phoenix-unlock"
REPO="https://github.com/mantikafasi/phoenix-unlock"
# 5bda2a9 is the 356.7 era patcher with the PhoenixLaunch anchor fix for 357.4
# (it patches every boolean candidate instead of requiring exactly one).
COMMIT="5bda2a9107d93db9f0b45667f1265d84b76678b0"

VDIR="$(cd "${1:?usage: phoenix-unlock.sh <version-dir>}" && pwd)"
shift || true
APK="$VDIR/apk/extracted"
OUT="$VDIR/apk/unlocked.apk"
ABI="${PHOENIX_ABI:-arm64_v8a}"
case "$ABI" in
  arm64_v8a) ;;
  *)
    echo "[phoenix-unlock] unsupported ABI $ABI; the sink is arm64 only" >&2
    exit 1
    ;;
esac

[ -f "$APK/base.apk" ] || {
  echo "[phoenix-unlock] no base.apk in $APK" >&2
  exit 1
}
[ -f "$APK/config.$ABI.apk" ] || {
  echo "[phoenix-unlock] no config.$ABI.apk in $APK" >&2
  exit 1
}
command -v node >/dev/null || {
  echo "[phoenix-unlock] node is required (the upstream patcher is JavaScript)" >&2
  exit 1
}

# Fetch once, then keep the checkout at the pinned commit. A dirty tree is
# always reset: this directory is toolchain state, not editable source.
if [ ! -d "$DEST/.git" ]; then
  echo "[phoenix-unlock] cloning $REPO"
  git clone --quiet --filter=blob:none --no-checkout "$REPO" "$DEST"
fi
if [ "$(git -C "$DEST" rev-parse HEAD 2>/dev/null || true)" != "$COMMIT" ]; then
  echo "[phoenix-unlock] checkout $COMMIT"
  if ! git -C "$DEST" fetch --quiet --filter=blob:none origin "$COMMIT" 2>/dev/null; then
    git -C "$DEST" fetch --quiet origin
  fi
  git -C "$DEST" -c advice.detachedHead=false checkout --quiet --force "$COMMIT"
fi
# Toolchain state, not editable source: drop tracked edits from a prior run so
# every tracked patch applies to the pinned base. Ignored files stay.
git -C "$DEST" reset --hard --quiet "$COMMIT"
git -C "$DEST" clean -fdq

# The pinned upstream patcher no longer finds the host access anchors. 359207
# keeps the gate in libapp.so's `2026-11-phoenix-app-access` evaluator, which
# libapp-gate.py opens after this stage; it also has no MESSAGE_CREATE registry
# slot. Apply the tracked patches so the host patcher skips absent anchors and
# leaves the plugin gateway anchor at zero; the dex PhoenixLaunch patch still
# runs and the native sink disables its gateway filters when the anchor is
# zero.
for patch in \
  phoenix-unlock-optional-host.patch \
  phoenix-unlock-short-rename.patch \
  phoenix-unlock-optional-registry.patch; do
  PATCH_FILE="$TOOLS/../patches/native/$patch"
  [ -f "$PATCH_FILE" ] || {
    echo "[phoenix-unlock] missing tracked patch $patch" >&2
    exit 1
  }
  if git -C "$DEST" apply --check "$PATCH_FILE" 2>/dev/null; then
    git -C "$DEST" apply "$PATCH_FILE"
  elif ! git -C "$DEST" apply --reverse --check "$PATCH_FILE" 2>/dev/null; then
    echo "[phoenix-unlock] cannot apply $patch" >&2
    exit 1
  fi
done

CONFIGS=()
for f in "$APK"/config.*.apk; do
  [ "$(basename "$f")" = "config.$ABI.apk" ] && continue
  CONFIGS+=("$f")
done

# No plugin host and no .js bundles. The final sink replaces the upstream
# `libplg.so`; an intermediate JS host would still break the no-JS rule.
if [ -n "${PHOENIX_PLUGINS:-}" ]; then
  echo "[phoenix-unlock] plugins are disabled; unset PHOENIX_PLUGINS" >&2
  exit 1
fi
ARGS=()

mkdir -p "$(dirname "$OUT")"
echo "[phoenix-unlock] upstream $COMMIT, ABI $ABI"
node "$DEST/web/tools/node-build.mjs" \
  "${ARGS[@]}" "$@" "$OUT" \
  "$APK/base.apk" "$APK/config.$ABI.apk" "${CONFIGS[@]}"
ls -la "$OUT"

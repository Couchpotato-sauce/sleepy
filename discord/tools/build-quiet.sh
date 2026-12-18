#!/usr/bin/env bash
# Build the native Android sink from patches/native/quiet-src.
#
# The source is copied into the phoenix-unlock plugin workspace (which
# tools/phoenix-unlock.sh fetches) so the workspace's hook and sigs crates are
# used, then the resulting libplg.so replaces patches/native/libplg-arm64.so.
#
# Usage: tools/build-quiet.sh
#   ANDROID_NDK=/path/to/ndk   override the bundled NDK
#   SLEEPY_SKIP_CHECK=1        skip tests and clippy
#   SLEEPY_CHECK_ONLY=1        run tests and clippy without building the sink
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DISCORD="$(cd "$HERE/.." && pwd)"
ROOT="$(cd "$DISCORD/.." && pwd)"
UPSTREAM="$DISCORD/tools/phoenix-unlock"
PLUGIN="$UPSTREAM/plugin"
PATCHES="$DISCORD/patches/native"
SOURCE="$PATCHES/quiet-src"
NDK="${ANDROID_NDK:-$ROOT/.research/android-ndk/android-ndk-r28c}"

[ -f "$PLUGIN/Cargo.toml" ] && [ -f "$PLUGIN/hook/src/jni.rs" ] || {
  echo "[quiet] plugin workspace missing; run tools/phoenix-unlock.sh once" >&2
  exit 1
}
[ -d "$NDK" ] || {
  echo "[quiet] NDK not found at $NDK; set ANDROID_NDK" >&2
  exit 1
}
BIN="$(ls -d "$NDK"/toolchains/llvm/prebuilt/*/bin | head -1)"
[ -x "$BIN/aarch64-linux-android28-clang" ] || {
  echo "[quiet] no aarch64-linux-android28-clang in $BIN" >&2
  exit 1
}

apply_upstream_patch() {
  patch --batch --forward --fuzz=0 -p1 -d "$UPSTREAM" --dry-run < "$PATCHES/$1"
  patch --batch --forward --fuzz=0 -p1 -d "$UPSTREAM" < "$PATCHES/$1"
}

# Reset Cargo.toml/Cargo.lock if an older quiet lockfile still pins direct serde.
if grep -A6 '^name = "quiet"$' "$PLUGIN/Cargo.lock" | grep -q '"serde"'; then
  git -C "$UPSTREAM" checkout -- plugin/Cargo.toml plugin/Cargo.lock
fi
# Register quiet and keep panic unwinding so the sink can forward on panic.
if ! grep -Eq '^members = .*"quiet"' "$PLUGIN/Cargo.toml"; then
  apply_upstream_patch quiet-workspace.patch
fi
# The upstream lock pins serde_json 1.0.154 and serde 1.0.229, which carry
# RUSTSEC-2026-0649/0650/0659 and a yanked serde family. Reapply the tracked
# delta before the locked build.
if ! grep -A1 'name = "serde_json"' "$PLUGIN/Cargo.lock" | grep -q 'version = "1.0.157"'; then
  apply_upstream_patch plugin-lock-serde.patch
fi
grep -Fxq 'panic = "unwind"' "$PLUGIN/Cargo.toml" &&
  grep -Fxq 'name = "quiet"' "$PLUGIN/Cargo.lock" || {
  echo "[quiet] incompatible workspace manifest or lockfile" >&2
  exit 1
}

echo "[quiet] syncing $SOURCE"
rm -rf "$PLUGIN/quiet"
mkdir -p "$PLUGIN/quiet"
cp -a "$SOURCE/." "$PLUGIN/quiet/"

# Apply the tracked hook changes, then rebuild picker.dex from the helper sources.
HELPER_SRC="$PATCHES/helper"
JAVA_DIR="$PLUGIN/hook/java"
HOOK_SRC="$PLUGIN/hook/src/jni.rs"
REGISTRY_SRC="$PLUGIN/hook/src/registry.rs"
MODULE_SRC="$PLUGIN/hook/src/module.rs"
if ! grep -q open_sleepy_settings "$HOOK_SRC"; then
  echo "[quiet] adding the helper hook"
  apply_upstream_patch hook-open-settings.patch
fi
if ! grep -q 'static UI_LOCK_HELD' "$HOOK_SRC"; then
  echo "[quiet] applying the baseline JNI hardening"
  apply_upstream_patch hook-hardening.patch
fi
if ! grep -q 'leyline_bridge_WasmRuntime_nativeDispatch' "$HOOK_SRC"; then
  echo "[quiet] adding the Leyline bridge names"
  apply_upstream_patch hook-leyline-bridge.patch
fi
if ! grep -q 'pub fn set_cosmetic_flags' "$HOOK_SRC"; then
  echo "[quiet] adding the native chat flag bridge"
  apply_upstream_patch hook-chat-cosmetics.patch
fi
JNI_MARKER=0
REGISTRY_MARKER=0
grep -q 'lock_or_recover' "$HOOK_SRC" && JNI_MARKER=1
grep -q 'panic in gateway hook' "$REGISTRY_SRC" && REGISTRY_MARKER=1
if [ "$JNI_MARKER" != "$REGISTRY_MARKER" ]; then
  echo "[quiet] the JNI panic-boundary patch is half-applied; reset the plugin checkout" >&2
  exit 1
fi
if [ "$JNI_MARKER" = 0 ]; then
  echo "[quiet] applying JNI panic-boundary hardening"
  apply_upstream_patch hook-jni-panic-boundaries.patch
fi
if ! grep -q 'static OPS_MID' "$HOOK_SRC"; then
  echo "[quiet] applying the JNI host-method fast path"
  apply_upstream_patch hook-ops-fastpath.patch
fi
if ! grep -q 'fn raw_bytes' "$REGISTRY_SRC" ||
   ! grep -q 'fn push_local_frame' "$HOOK_SRC" ||
   ! grep -q 'base != q.name' "$MODULE_SRC"; then
  echo "[quiet] applying the audit JNI and ELF hardening"
  apply_upstream_patch hook-audit-fixes.patch
fi
cp "$HELPER_SRC/Sleepy.java" "$JAVA_DIR/phx/Sleepy.java"
ANDROID_JAR="${ANDROID_JAR:-$(for root in "${ANDROID_SDK:-}" "${ANDROID_HOME:-}" \
  "$HOME/portable-tools/android-sdk" "$HOME/Android/Sdk"; do
  [ -n "$root" ] && [ -d "$root/platforms" ] || continue
  find "$root/platforms" -mindepth 2 -maxdepth 2 -name android.jar
done | sort -V | tail -1)}"
[ -f "$ANDROID_JAR" ] || {
  echo "[quiet] android.jar not found; set ANDROID_JAR or ANDROID_SDK" >&2
  exit 1
}
command -v javac >/dev/null || {
  echo "[quiet] javac is required to build the settings helper" >&2
  exit 1
}
HELPER_BUILD="$(mktemp -d)"
trap 'rm -rf "$HELPER_BUILD"' EXIT
javac --release 8 -nowarn -cp "$ANDROID_JAR" -d "$HELPER_BUILD/classes" \
  "$JAVA_DIR/phx/Sleepy.java"
"$DISCORD/tools/jre17/bin/java" \
  -cp "$DISCORD/tools/dex2jar/dex-tools-v2.4/lib/dx-30.0.2.jar" \
  com.android.dx.command.Main --dex --output="$HELPER_BUILD/picker.dex" \
  "$HELPER_BUILD/classes"
if [ ! -f "$JAVA_DIR/picker.dex" ] || ! cmp -s "$HELPER_BUILD/picker.dex" "$JAVA_DIR/picker.dex"; then
  cp "$HELPER_BUILD/picker.dex" "$JAVA_DIR/picker.dex"
fi
echo "[quiet] helper dex: $(stat -c %s "$JAVA_DIR/picker.dex") bytes"

cd "$PLUGIN"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android28-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/clang"
# Current Phoenix builds no longer link liblog. The sink is injected by renaming the host's
# libjnigraphics DT_NEEDED entry, so keep that dependency for the host's
# AndroidBitmap imports.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=--target=aarch64-linux-android28 -Clink-arg=-Wl,-z,max-page-size=16384 -Clink-arg=-Wl,--gc-sections -Clink-arg=-Wl,--icf=safe -Clink-arg=-Wl,-O2 -Clink-arg=-Wl,--no-as-needed -Clink-arg=-ljnigraphics --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=c --remap-path-prefix=$PLUGIN=p"

if [ "${SLEEPY_SKIP_CHECK:-0}" != "1" ]; then
  cargo test --locked -p quiet -p hook
  cargo clippy --locked -p quiet -p hook --no-deps -- -D warnings
fi
if [ "${SLEEPY_CHECK_ONLY:-0}" = "1" ]; then
  echo "[quiet] check-only mode: sink tests and Clippy passed"
  exit 0
fi
cargo build --locked --release --target aarch64-linux-android -p quiet

cp "target/aarch64-linux-android/release/libplg.so" "$SOURCE/../libplg-arm64.so"
sha256sum "$SOURCE/../libplg-arm64.so"
echo "[quiet] template ready; 02-patch.sh fills the build ID and registry anchor"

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
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DISCORD="$(cd "$HERE/.." && pwd)"
ROOT="$(cd "$DISCORD/.." && pwd)"
PLUGIN="$DISCORD/tools/phoenix-unlock/plugin"
SOURCE="$DISCORD/patches/native/quiet-src"
NDK="${ANDROID_NDK:-$ROOT/.research/android-ndk/android-ndk-r28c}"

[ -d "$PLUGIN/quiet" ] || {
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

echo "[quiet] syncing $SOURCE"
cp -a "$SOURCE/." "$PLUGIN/quiet/"

# The settings entry needs a Java helper in the dex libplg loads. Apply the
# hook wrapper once, then rebuild picker.dex from the helper sources.
HELPER_SRC="$DISCORD/patches/native/helper"
JAVA_DIR="$PLUGIN/hook/java"
HOOK_SRC="$PLUGIN/hook/src/jni.rs"
if ! grep -q open_sleepy_settings "$HOOK_SRC"; then
  echo "[quiet] adding the helper hook"
  patch -p1 -d "$DISCORD/tools/phoenix-unlock" --forward \
    < "$DISCORD/patches/native/hook-open-settings.patch"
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
  "$JAVA_DIR"/phx/*.java
"$DISCORD/tools/jre17/bin/java" \
  -cp "$DISCORD/tools/dex2jar/dex-tools-v2.4/lib/dx-30.0.2.jar" \
  com.android.dx.command.Main --dex --output="$HELPER_BUILD/picker.dex" \
  "$HELPER_BUILD/classes"
cp "$HELPER_BUILD/picker.dex" "$JAVA_DIR/picker.dex"
echo "[quiet] helper dex: $(stat -c %s "$JAVA_DIR/picker.dex") bytes"

cd "$PLUGIN"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android28-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=--target=aarch64-linux-android28 -Clink-arg=-Wl,-z,max-page-size=16384 -Clink-arg=-Wl,--gc-sections -Clink-arg=-Wl,--icf=safe -Clink-arg=-Wl,-O2"

if [ "${SLEEPY_SKIP_CHECK:-0}" != "1" ]; then
  cargo test -p quiet
  cargo clippy -p quiet --no-deps -- -D warnings
fi
cargo build --release --target aarch64-linux-android -p quiet

cp "target/aarch64-linux-android/release/libplg.so" "$SOURCE/../libplg-arm64.so"
sha256sum "$SOURCE/../libplg-arm64.so"
echo "[quiet] template ready; 02-patch.sh fills the build ID and registry anchor"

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

cd "$PLUGIN"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android28-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=--target=aarch64-linux-android28 -Clink-arg=-Wl,-z,max-page-size=16384"

if [ "${SLEEPY_SKIP_CHECK:-0}" != "1" ]; then
  cargo test -p quiet
  cargo clippy -p quiet --no-deps -- -D warnings
fi
cargo build --release --target aarch64-linux-android -p quiet

cp "target/aarch64-linux-android/release/libplg.so" "$SOURCE/../libplg-arm64.so"
sha256sum "$SOURCE/../libplg-arm64.so"
echo "[quiet] template ready; 02-patch.sh fills the build ID and registry anchor"

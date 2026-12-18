#!/bin/sh
# Build the desktop loader from this source tree.
#
# The shipped loader targets the current Linux Phoenix desktop build from
# target.conf; older recipes are gone. sigscan works on the same build
# offline. Do not use a workspace-wide --all-features build for the loader
# artifact.
set -eu
cd "$(dirname "$0")"

cargo test --locked -p sleepy-quiet
cargo clippy --locked -p sleepy-quiet --all-targets -- -D warnings
cargo clippy --locked -p phoenix-hook --all-targets -- -D warnings
cargo test --locked --release -p phoenix-hook -p phoenix-sigs
cargo clippy --locked --release -p phoenix-sigs -p sigscan -- -D warnings

cargo check --locked -p sleepy-quiet --no-default-features --features desktop

# Build sigscan for offline checks, then the loader. lld folds identical
# functions and packs relative relocations into DT_RELR, which trims the
# loader without changing its behavior. DT_RELR needs glibc 2.36 or newer.
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${HOME}/.cargo=/cargo --remap-path-prefix=${HOME}/.rustup=/rustup"
if command -v ld.lld >/dev/null 2>&1; then
  RUSTFLAGS="${RUSTFLAGS} -C link-arg=-fuse-ld=lld -C link-arg=-Wl,--icf=all -C link-arg=-Wl,-O2 -C link-arg=-Wl,-z,pack-relative-relocs"
fi
export RUSTFLAGS
cargo build --locked --release --target-dir target -p sigscan

# Build std without its backtrace symbolizer when nightly rust-src is present;
# the loader's panic boundaries still unwind. Older toolchains and
# SLEEPY_STABLE_BUILD=1 fall back to the stock stable std.
build_std=0
if [ "${SLEEPY_STABLE_BUILD:-0}" != 1 ]; then
  nightly_sysroot=$(rustc +nightly --print sysroot 2>/dev/null || true)
  if [ -n "$nightly_sysroot" ] &&
     [ -d "$nightly_sysroot/lib/rustlib/src/rust/library" ]; then
    build_std=1
  fi
fi
if [ "$build_std" = 1 ]; then
  # Caught panics log their message; dropping the file and line metadata in
  # panic locations trims about 25 KB from the loader.
  RUSTFLAGS="${RUSTFLAGS:-} -Zlocation-detail=none" \
  cargo +nightly build --locked --release --target-dir target -p sleepy-quiet \
    -Zbuild-std=std,panic_unwind -Zbuild-std-features=panic-unwind
else
  printf '%s\n' 'build.sh: nightly rust-src not found; building stable std (larger loader)' >&2
  cargo build --locked --release --target-dir target -p sleepy-quiet
fi

tmp=$(mktemp ../native/libphoenix.so.XXXXXX)
trap 'rm -f -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
install -m 755 -- target/release/libsleepy_quiet.so "$tmp"
strip --strip-all --remove-section=.comment "$tmp"
mv -fT -- "$tmp" ../native/libphoenix.so
printf 'Loader: '
sha256sum ../native/libphoenix.so

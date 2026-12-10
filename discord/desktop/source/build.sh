#!/bin/sh
# Build the desktop loader from this source tree.
#
# The shipped loader targets Linux Phoenix 2.0.101368; older recipes are
# gone. sigscan works on the same build offline. Do not use a
# workspace-wide --all-features build for the loader artifact.
set -eu
cd "$(dirname "$0")"

cargo test --locked -p sleepy-quiet
cargo clippy --locked -p sleepy-quiet --all-targets -- -D warnings
cargo clippy --locked -p phoenix-hook --all-targets -- -D warnings
cargo test --locked --release -p phoenix-hook -p phoenix-sigs
cargo clippy --locked --release -p phoenix-sigs -p sigscan -- -D warnings

cargo check --locked -p sleepy-quiet --no-default-features --features phoenix-101368

# Build sigscan for offline checks, then the loader. lld folds identical
# functions, which trims the loader without changing its behavior.
if command -v ld.lld >/dev/null 2>&1; then
  RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-fuse-ld=lld -C link-arg=-Wl,--icf=all -C link-arg=-Wl,-O2"
  export RUSTFLAGS
fi
cargo build --locked --release --target-dir target -p sigscan
cargo build --locked --release --target-dir target -p sleepy-quiet

tmp=$(mktemp ../native/libphoenix.so.XXXXXX)
trap 'rm -f -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
install -m 755 -- target/release/libsleepy_quiet.so "$tmp"
strip --strip-all "$tmp"
mv -fT -- "$tmp" ../native/libphoenix.so
printf 'Loader: '
sha256sum ../native/libphoenix.so

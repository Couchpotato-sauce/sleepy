#!/bin/sh
# Build the desktop loader from this source tree.
#
# The shipped loader targets Linux Phoenix 0.1.0.2498; the 2334 and 2383
# recipes are gone. sigscan works on the same build offline. Do not use a
# workspace-wide --all-features build for the loader artifact.
set -eu
cd "$(dirname "$0")"

cargo test --locked -p sleepy-quiet
cargo clippy --locked -p sleepy-quiet --all-targets -- -D warnings
cargo test --locked --release -p phoenix-hook -p phoenix-sigs
cargo clippy --locked --release -p phoenix-sigs -p sigscan -- -D warnings

# The 2498 target is the only supported one.
cargo check --locked -p sleepy-quiet --no-default-features --features phoenix-2498

# Build sigscan for offline checks, then the 2498 loader.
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

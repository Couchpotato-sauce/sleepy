#!/bin/sh
# Build the desktop loader from this source tree.
set -eu
cd "$(dirname "$0")"
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --release -p phoenix-hook -p phoenix-sigs
cargo clippy --locked --release --workspace --all-targets --all-features -- -D warnings
# Use the same target directory that the install step reads.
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

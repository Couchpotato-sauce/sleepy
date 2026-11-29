#!/bin/sh
# Build the desktop loader from this source tree.
set -eu
cd "$(dirname "$0")"
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets --all-features -- -D warnings
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../native/libphoenix.so
cargo build -p sigscan --release
printf 'Loader: '
sha256sum target/release/libsleepy_quiet.so

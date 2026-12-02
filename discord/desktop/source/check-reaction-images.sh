#!/bin/sh
# Exercise the exact Linux 2334 reaction paths without a profile or network.
set -eu
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  printf '%s\n' 'Usage: check-reaction-images.sh <extracted Phoenix 2334 root> [libphoenix.so]' >&2
  exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(realpath -- "$1")
loader=$(realpath -- "${2:-$here/../native/libphoenix.so}")
fixture="$root/usr/bin/discord-phoenix"
if [ ! -x "$fixture" ] || [ ! -f "$loader" ] ||
   ! readelf -n -- "$fixture" | grep -q 'Build ID: cbe4ba16fbcb47d4653b5a666f7dd6f65bcbb825$'; then
  printf '%s\n' 'Need the Linux 2334 fixture and a built loader.' >&2
  exit 2
fi

run() {
  bwrap --unshare-all --die-with-parent --clearenv \
    --ro-bind /usr /usr --ro-bind /lib /lib --ro-bind /lib64 /lib64 \
    --ro-bind "$root" /app --ro-bind "$loader" /libphoenix.so \
    --ro-bind "$here/reaction-images.gdb" /probe.gdb \
    --proc /proc --dev /dev --tmpfs /tmp --dir /home/test --chdir /tmp \
    --setenv PATH /usr/bin --setenv LC_ALL C --setenv HOME /home/test \
    --setenv XDG_CACHE_HOME /tmp/cache --setenv XDG_CONFIG_HOME /tmp/config \
    --setenv XDG_DATA_HOME /tmp/data --setenv SLEEPY_SYSTEM_FONT sans-serif \
    "$@" /usr/bin/gdb --batch --nx --quiet -iex 'set auto-load off' \
    -x /probe.gdb /app/usr/bin/discord-phoenix
}
run
run --setenv SLEEPY_NO_EMOJI_STATIC 1

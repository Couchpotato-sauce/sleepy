#!/bin/sh
# Discord Phoenix with the native quiet hooks and the native Vulkan paint layer.
#
# There is no JavaScript plugin runtime: libphoenix.so is the native loader
# built from native/sleepy-quiet-src. Its HTTP and gateway filters read
# $XDG_CONFIG_HOME/discord-phoenix/quiet.json (created with defaults on first
# run) and reload it while Discord runs.

data="${XDG_DATA_HOME:-$HOME/.local/share}/discord-phoenix"
prefix="${PHOENIX_PREFIX:-/usr}"
libdir="$prefix/lib/discord-phoenix"
sharedir="$prefix/share/discord-phoenix"

# NoTrack cleanup, once per package version. The filters block future uploads;
# this removes the analytics rows and queued Sentry envelopes that predate them.
cleanup="$data/.nottrack-2208-3"
if [ ! -e "$cleanup" ]; then
  rm -rf "$data"/crashes/sentry-queue/* 2>/dev/null || true
  if command -v sqlite3 >/dev/null 2>&1; then
    for db in "$data"/store/*/cache.sqlite; do
      [ -e "$db" ] || continue
      sqlite3 "$db" \
        "DELETE FROM analytics; DELETE FROM prefs WHERE k IN ('libdiscord.apex_tracked_exposures','libdiscord.system_analytics.hardware_detected_hash');" \
        >/dev/null 2>&1 || true
    done
  fi
  : > "$cleanup"
fi

# The GPUI row hook removes the Nitro, Shop and Quests rows from layout. The
# native Vulkan paint layer is an opt-in fallback; enable it with
# `"visualHide": true` in quiet.json.
quiet=${XDG_CONFIG_HOME:-$HOME/.config}/discord-phoenix/quiet.json
visual=0
if [ -f "$quiet" ] && grep -Eq '"visualHide"[[:space:]]*:[[:space:]]*true' "$quiet"; then
  visual=1
fi
if [ "$visual" = 1 ] && [ -f "$libdir/layers/VK_LAYER_sleepy_hide.json" ]; then
  export VK_LAYER_PATH="$libdir/layers${VK_LAYER_PATH:+:$VK_LAYER_PATH}"
  export VK_INSTANCE_LAYERS="VK_LAYER_sleepy_hide${VK_INSTANCE_LAYERS:+:$VK_INSTANCE_LAYERS}"
fi

# Fewer malloc arenas keep idle RSS lower without changing Discord's code.
# The thresholds make large allocations use mmap and free at the top of the
# heap return to the kernel immediately; both cost a little CPU on bursts and
# save tens of megabytes on a busy account.
export MALLOC_ARENA_MAX=2
export MALLOC_MMAP_THRESHOLD_=131072
export MALLOC_TRIM_THRESHOLD_=131072
export MALLOC_TOP_PAD_=65536
export LD_PRELOAD="$libdir/libphoenix.so${LD_PRELOAD:+:$LD_PRELOAD}"

# Discord's release builds keep the token in memory when no secret service
# answers. Its own file store writes a 0600 secrets.json under the app data
# directory, which survives restarts without gnome-keyring or kwallet.
case " $* " in
  *" --secrets "*|*" --secrets="*) ;;
  *) set -- --secrets file "$@" ;;
esac
exec /opt/discord-phoenix/usr/bin/discord-phoenix "$@"

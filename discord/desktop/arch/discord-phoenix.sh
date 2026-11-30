#!/bin/sh
# Discord Phoenix with Sleepy's native loader.
#
# The extracted app tree comes from the Sunbird AppImage. Login, store and
# cache stay in the app's data directory; the loader log is discarded unless
# SLEEPY_LOG_PATH names a file.

case "${XDG_DATA_HOME:-}" in
  ""|/*) ;;
  *) echo "discord-phoenix: XDG_DATA_HOME must be absolute" >&2; exit 1 ;;
esac

root="${SLEEPY_PHOENIX_ROOT:-__ROOT__}"
base="${XDG_DATA_HOME:-$HOME/.local/share}/discord-phoenix"
libdir="${SLEEPY_PHOENIX_LIB:-$HOME/.local/lib/discord-phoenix}"
case "$root" in
  /*) ;;
  *) printf '%s\n' 'discord-phoenix: app root must be absolute' >&2; exit 1 ;;
esac
case "$libdir" in
  *[:[:space:]]*) printf '%s\n' 'discord-phoenix: unsupported loader path' >&2; exit 1 ;;
  /*) ;;
  *) printf '%s\n' 'discord-phoenix: loader directory must be absolute' >&2; exit 1 ;;
esac
case "$base" in
  /*) ;;
  *) printf '%s\n' 'discord-phoenix: data directory must be absolute' >&2; exit 1 ;;
esac

if [ ! -x "$root/usr/bin/discord-phoenix" ]; then
  echo "discord-phoenix: missing $root/usr/bin/discord-phoenix" >&2
  exit 1
fi
if [ ! -r "$libdir/libphoenix.so" ] ||
   [ "$(od -An -tx1 -N4 -- "$libdir/libphoenix.so" 2>/dev/null | tr -d ' \n')" != 7f454c46 ]; then
  echo "discord-phoenix: $libdir/libphoenix.so is missing or not an ELF loader" >&2
  exit 1
fi
case "${SLEEPY_LOG_PATH:-}" in
  ""|/*) ;;
  *) echo "discord-phoenix: SLEEPY_LOG_PATH must be absolute" >&2; exit 1 ;;
esac

umask 077
mkdir -p -- "$base" "$base/cache" || exit 1
data="$base/discord-phoenix"

# A system package seed is root-owned, so the loader cannot read it in place.
# Copy it to the user cache when it is newer than the cache copy.
seed_src="$libdir/quiet-locators.json"
seed_dst="$base/cache/discord-phoenix/quiet-locators.json"
if [ -f "$seed_src" ] && ! cmp -s -- "$seed_src" "$seed_dst" 2>/dev/null; then
  mkdir -p -- "${seed_dst%/*}" 2>/dev/null || true
  install -m600 -- "$seed_src" "$seed_dst" 2>/dev/null || true
fi

# Wait only when a profile still needs the tag migration. Once every profile
# has its marker, an existing client must not delay the launch.
migration_pending=0
if [ -d "$data/store" ]; then
  for profile in "$data/store"/*; do
    [ -d "$profile" ] || continue
    [ -e "$profile/.server-tags-v3" ] || { migration_pending=1; break; }
  done
fi
# Count only a running app binary. The launcher script itself also has the
# process name `discord-phoenix`, so pgrep alone always sees one client.
client_running() {
  for pid in $(pgrep -u "$(id -u)" -x discord-phoenix 2>/dev/null); do
    [ "$pid" = "$$" ] && continue
    exe=$(readlink "/proc/$pid/exe" 2>/dev/null)
    # A package replacement unlinks the running binary; the kernel reports it
    # with a " (deleted)" suffix that is not part of the path. Compare the
    # basename so a client from either install tree still blocks maintenance.
    case "$exe" in
      *" (deleted)") exe=${exe%" (deleted)"} ;;
    esac
    [ "${exe##*/}" = "discord-phoenix" ] && return 0
  done
  return 1
}
running=1
if command -v pgrep >/dev/null 2>&1; then
  if ! client_running; then
    running=0
  elif [ "$migration_pending" = 1 ]; then
    for _ in 1 2 3 4 5; do
      if ! client_running; then
        running=0
        break
      fi
      sleep 1
    done
  fi
fi
if [ "$running" = 0 ] && [ -O "$base" ] && [ ! -L "$base" ] &&
   [ -O "$data" ] && [ ! -L "$data" ]; then
  for d in "$data/crashes" "$data/voice-logs"; do
    if [ -d "$d" ] && [ ! -L "$d" ]; then
      find "$d" -mindepth 1 -maxdepth 1 -exec rm -rf -- {} + 2>/dev/null || true
    fi
  done
  rm -f -- "$data/perf-run.json"
fi

# The CLI reads the same absolute settings path as the loader. Perform file
# maintenance before exporting LD_PRELOAD, so Python never maps the loader.
helper="$HOME/.local/bin/discord-phoenix-quiet"
if [ ! -x "$helper" ] && command -v discord-phoenix-quiet >/dev/null 2>&1; then
  helper=$(command -v discord-phoenix-quiet)
fi
if [ -x /usr/bin/python3 ] && [ -f "$helper" ] &&
   [ "$(/usr/bin/python3 -I "$helper" _prepare "$data" "$running")" = h265 ]; then
  export LIBDISCORD_VIDEO_DENY_CODECS=H265
fi

export XDG_DATA_HOME="$base"
export XDG_CACHE_HOME="$base/cache"
export LIBDISCORD_DATA_DIR="$data"
export SLEEPY_LOG_PATH="${SLEEPY_LOG_PATH:-/dev/null}"
# Match the allocator and diagnostic environment used by the native build.
export MALLOC_ARENA_MAX=2
export MALLOC_MMAP_THRESHOLD_=131072
export MALLOC_TRIM_THRESHOLD_=131072
export MALLOC_TOP_PAD_=65536
export RUST_LOG="${RUST_LOG:-error,discord_desktop_voice::voice::video=error,discord_desktop_platform::frames=error,golive_diag=error,media_engine=error,libdave=error,dave=error,video_jitter=warn,video_pipeline=error,cros_codecs=error,libdiscord_voice=error}"
export LD_PRELOAD="$libdir/libphoenix.so${LD_PRELOAD:+:$LD_PRELOAD}"

if [ "${QUIET_STDERR:-}" = 1 ]; then
  exec "$root/usr/bin/discord-phoenix" --secrets file "$@"
fi
exec "$root/usr/bin/discord-phoenix" --secrets file "$@" >/dev/null 2>&1

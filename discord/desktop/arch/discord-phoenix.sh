#!/bin/sh
# Discord Phoenix with Sleepy's native loader.
#
# The extracted app tree comes from the Sunbird AppImage. Login, store and
# cache stay in the app's data directory; the loader log is discarded unless
# SLEEPY_LOG_PATH names a file.
set -u

if [ -z "${HOME:-}" ] || [ "${HOME#/}" = "$HOME" ]; then
  echo "discord-phoenix: HOME must be an absolute path" >&2
  exit 1
fi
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
safe_owned_dir() {
  [ -d "$1" ] && [ ! -L "$1" ] &&
    { [ "$(stat -c %u -- "$1" 2>/dev/null)" = "$(id -u)" ] ||
      [ "$(stat -c %u -- "$1" 2>/dev/null)" = 0 ]; } &&
    [ -z "$(find "$1" -maxdepth 0 -perm /022 -print 2>/dev/null)" ]
}
for dir in "$root" "$libdir"; do
  if ! safe_owned_dir "$dir"; then
    echo "discord-phoenix: unsafe app or loader directory: $dir" >&2
    exit 1
  fi
done
loader="$libdir/libphoenix.so"
if [ ! -f "$loader" ] || [ -L "$loader" ] || [ ! -r "$loader" ] ||
   [ "$(od -An -tx1 -N20 -- "$loader" 2>/dev/null | tr -d ' \n')" != 7f454c4602010100000000000000000003003e00 ]; then
  echo "discord-phoenix: $loader is missing or not an ELF loader" >&2
  exit 1
fi
loader_uid=$(stat -c %u -- "$loader" 2>/dev/null)
if [ "$loader_uid" != "$(id -u)" ] && [ "$loader_uid" != 0 ]; then
  echo "discord-phoenix: $loader is owned by another account" >&2
  exit 1
fi
if [ -n "$(find "$loader" -maxdepth 0 -perm /022 -print 2>/dev/null)" ]; then
  echo "discord-phoenix: $loader is group- or world-writable" >&2
  exit 1
fi
case "${SLEEPY_LOG_PATH:-}" in
  ""|/*) ;;
  *) echo "discord-phoenix: SLEEPY_LOG_PATH must be absolute" >&2; exit 1 ;;
esac

umask 077
mkdir -p -- "$base" "$base/cache" || exit 1
data="$base/discord-phoenix"

# Writable files in this root can redirect the app, the cache or the loader
# settings. Refuse a data or cache directory another account can replace.
safe_dir() {
  [ -d "$1" ] && [ ! -L "$1" ] &&
    [ "$(stat -c %u -- "$1" 2>/dev/null)" = "$(id -u)" ] &&
    [ -z "$(find "$1" -maxdepth 0 -perm /022 -print 2>/dev/null)" ]
}
for dir in "$base" "$base/cache"; do
  if ! safe_dir "$dir"; then
    printf 'discord-phoenix: unsafe data directory: %s\n' "$dir" >&2
    exit 1
  fi
done

# A system package seed is root-owned, so the loader cannot read it in place.
# Copy it only when the cache is missing or older. A loader that scanned a
# different build (2383) writes a newer cache; the next launch must keep it.
seed_src="$libdir/quiet-locators.json"
seed_dst="$base/cache/discord-phoenix/quiet-locators.json"
seed_uid=$(stat -c %u -- "$seed_src" 2>/dev/null)
if [ -f "$seed_src" ] && [ ! -L "$seed_src" ] &&
   { [ "$seed_uid" = "$(id -u)" ] || [ "$seed_uid" = 0 ]; } &&
   [ -z "$(find "$seed_src" -maxdepth 0 -perm /022 -print 2>/dev/null)" ] &&
   { [ ! -f "$seed_dst" ] || [ "$seed_src" -nt "$seed_dst" ]; }; then
  mkdir -p -- "${seed_dst%/*}" 2>/dev/null || true
  if safe_dir "${seed_dst%/*}"; then
    seed_tmp=$(mktemp "${seed_dst}.XXXXXX" 2>/dev/null) || seed_tmp=
    if [ -n "$seed_tmp" ]; then
      if install -m600 -- "$seed_src" "$seed_tmp" 2>/dev/null; then
        mv -fT -- "$seed_tmp" "$seed_dst" 2>/dev/null || rm -f -- "$seed_tmp"
      else
        rm -f -- "$seed_tmp"
      fi
    fi
  fi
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
if [ "$running" = 0 ] && safe_dir "$base" && safe_dir "$data"; then
  for d in "$data/crashes" "$data/voice-logs"; do
    if safe_dir "$d"; then
      find "$d" -mindepth 1 -maxdepth 1 -exec rm -rf -- {} + 2>/dev/null || true
    fi
  done
  rm -f -- "$data/perf-run.json"
fi

# A marker asks for sanitized element ids and hide decisions in the loader
# log. Digits are replaced, so the log holds component names rather than
# account or channel ids.
if [ -e "$base/.log-div-ids" ]; then
  export SLEEPY_LOG_UI=1
  SLEEPY_LOG_PATH="${SLEEPY_LOG_PATH:-$base/div.log}"
  rm -f -- "$base/.log-div-ids"
fi

# The CLI reads the same absolute settings path as the loader. Perform file
# maintenance before exporting LD_PRELOAD, so Python never maps the loader.
helper="$HOME/.local/bin/discord-phoenix-quiet"
if [ ! -x "$helper" ] && command -v discord-phoenix-quiet >/dev/null 2>&1; then
  helper=$(command -v discord-phoenix-quiet)
fi
safe_helper=0
helper_dir=${helper%/*}
if [ -f "$helper" ] && [ ! -L "$helper" ] && [ -x "$helper" ] &&
   [ -d "$helper_dir" ] && [ ! -L "$helper_dir" ] &&
   [ -z "$(find "$helper" -maxdepth 0 -perm /022 -print 2>/dev/null)" ] &&
   [ -z "$(find "$helper_dir" -maxdepth 0 -perm /022 -print 2>/dev/null)" ]; then
  # The system helper is root-owned; a rootless one belongs to this user.
  helper_uid=$(stat -c %u -- "$helper" 2>/dev/null)
  helper_dir_uid=$(stat -c %u -- "$helper_dir" 2>/dev/null)
  if { [ "$helper_uid" = "$(id -u)" ] || [ "$helper_uid" = 0 ]; } &&
     { [ "$helper_dir_uid" = "$(id -u)" ] || [ "$helper_dir_uid" = 0 ]; }; then
    safe_helper=1
  fi
fi
if [ -x /usr/bin/python3 ] && [ "$safe_helper" = 1 ] &&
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
default_log="error,discord_desktop_voice::voice::video=error,"
default_log="${default_log}discord_desktop_platform::frames=error,"
default_log="${default_log}golive_diag=error,media_engine=error,libdave=error,"
default_log="${default_log}dave=error,video_jitter=warn,"
default_log="${default_log}video_pipeline=error,cros_codecs=error,"
default_log="${default_log}libdiscord_voice=error"
export RUST_LOG="${RUST_LOG:-$default_log}"
export LD_PRELOAD="$libdir/libphoenix.so${LD_PRELOAD:+:$LD_PRELOAD}"

if [ "${QUIET_STDERR:-}" = 1 ]; then
  exec "$root/usr/bin/discord-phoenix" --secrets file "$@"
fi
exec "$root/usr/bin/discord-phoenix" --secrets file "$@" >/dev/null 2>&1

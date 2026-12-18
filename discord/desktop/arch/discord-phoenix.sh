#!/bin/sh
# Discord Phoenix with Sleepy's native loader.
#
# The extracted app tree comes from the Discord Phoenix development build.
# Login, store and cache stay in the app's data directory; the loader log is
# discarded unless SLEEPY_LOG_PATH names a file.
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
# One stat per path: type, owner, and no group/other write. Symlinks report
# their own type and are rejected before the path is used.
path_uid_perm() {
  # Keep the file-type words in English whatever the user's locale is.
  LC_ALL=C stat -c '%u %a %F' -- "$1" 2>/dev/null
}
dir_safe() {
  allow=${2:-}
  set -- $(path_uid_perm "$1") || return 1
  [ "${3:-}" = "directory" ] || return 1
  case "$2" in *[2367]?|*[2367]) return 1 ;; esac
  [ "$1" = "$euid" ] || { [ "$allow" = "allow-root" ] && [ "$1" = "0" ]; }
}
file_safe() {
  allow=${2:-}
  set -- $(path_uid_perm "$1") || return 1
  case "${3:-}" in regular|regular\ *) ;; *) return 1 ;; esac
  case "$2" in *[2367]?|*[2367]) return 1 ;; esac
  [ "$1" = "$euid" ] || { [ "$allow" = "allow-root" ] && [ "$1" = "0" ]; }
}
euid=$(id -u)
# Check several paths from one `stat` call. `path_uid_perm` stays for the
# other checks; these parse the same `%u %a %F` fields without a fork each.
dir_meta() {
  allow=${2:-}
  set -- $1
  [ "${3:-}" = "directory" ] || return 1
  case "${2:-}" in *[2367]?|*[2367]) return 1 ;; esac
  [ "${1:-}" = "$euid" ] || { [ "$allow" = "allow-root" ] && [ "${1:-}" = "0" ]; }
}
file_meta() {
  allow=${2:-}
  set -- $1
  [ "${3:-}" = "regular" ] || return 1
  case "${2:-}" in *[2367]?|*[2367]) return 1 ;; esac
  [ "${1:-}" = "$euid" ] || { [ "$allow" = "allow-root" ] && [ "${1:-}" = "0" ]; }
}
loader="$libdir/libphoenix.so"
paths_meta=$(LC_ALL=C stat -c '%u %a %F' -- "$root" "$libdir" "$loader" 2>/dev/null) || paths_meta=
root_meta= lib_meta= loader_meta=
{
  IFS= read -r root_meta || root_meta=
  IFS= read -r lib_meta || lib_meta=
  IFS= read -r loader_meta || loader_meta=
} <<EOF
$paths_meta
EOF
if ! dir_meta "$root_meta" allow-root; then
  echo "discord-phoenix: unsafe app or loader directory: $root" >&2
  exit 1
fi
if ! dir_meta "$lib_meta" allow-root; then
  echo "discord-phoenix: unsafe app or loader directory: $libdir" >&2
  exit 1
fi
if [ -z "$loader_meta" ] || ! file_meta "$loader_meta" allow-root || [ ! -r "$loader" ] ||
   [ "$(od -An -tx1 -N20 -- "$loader" 2>/dev/null | tr -d ' \n')" != 7f454c4602010100000000000000000003003e00 ]; then
  echo "discord-phoenix: $loader is missing or not an ELF loader" >&2
  exit 1
fi
app="$root/usr/bin/discord-phoenix"
app_meta=$(LC_ALL=C stat -c '%u %a %F' -- "$app" 2>/dev/null) || app_meta=
if ! file_meta "$app_meta" allow-root || [ ! -x "$app" ]; then
  echo "discord-phoenix: unsafe or missing app binary: $app" >&2
  exit 1
fi
base_safe=0 cache_safe=0
case "${SLEEPY_LOG_PATH:-}" in
  ""|/*) ;;
  *) echo "discord-phoenix: SLEEPY_LOG_PATH must be absolute" >&2; exit 1 ;;
esac

umask 077
[ -d "$base" ] && [ -d "$base/cache" ] || mkdir -p -- "$base" "$base/cache" || exit 1
data="$base/discord-phoenix"

# Writable files in this root can redirect the app, the cache or the loader
# settings. Refuse a data or cache directory another account can replace.
base_meta=$(LC_ALL=C stat -c '%u %a %F' -- "$base" "$base/cache" 2>/dev/null) || base_meta=
base_info= cache_info=
{
  IFS= read -r base_info || base_info=
  IFS= read -r cache_info || cache_info=
} <<EOF
$base_meta
EOF
if dir_meta "$base_info"; then base_safe=1
else printf 'discord-phoenix: unsafe data directory: %s\n' "$base" >&2; exit 1; fi
if dir_meta "$cache_info"; then cache_safe=1
else printf 'discord-phoenix: unsafe data directory: %s\n' "$base/cache" >&2; exit 1; fi

# A system package seed is root-owned, so the loader cannot read it in place.
# Copy it only when the cache is missing or older. A loader that scanned a
# different build (2383) writes a newer cache; the next launch must keep it.
seed_src="$libdir/quiet-locators.json"
seed_dst="$base/cache/discord-phoenix/quiet-locators.json"
if { [ ! -f "$seed_dst" ] || [ "$seed_src" -nt "$seed_dst" ]; } &&
   file_safe "$seed_src" allow-root; then
  seed_dir="${seed_dst%/*}"
  mkdir -p -- "$seed_dir" 2>/dev/null || true
  if dir_safe "$seed_dir"; then
    seed_tmp=$(mktemp "$seed_dst.XXXXXX" 2>/dev/null) || seed_tmp=
    if [ -n "$seed_tmp" ]; then
      if install -m600 -- "$seed_src" "$seed_tmp" 2>/dev/null; then
        mv -fT -- "$seed_tmp" "$seed_dst" 2>/dev/null || rm -f -- "$seed_tmp"
      else
        rm -f -- "$seed_tmp"
      fi
    fi
  fi
fi

# A marker asks for sanitized element ids and hide decisions in the loader
# log. Digits are replaced, so the log holds component names rather than
# account or channel ids.
if [ -e "$base/.log-div-ids" ]; then
  export SLEEPY_LOG_UI=1
  export SLEEPY_LOG_DIV_IDS=1
  SLEEPY_LOG_PATH="${SLEEPY_LOG_PATH:-$base/div.log}"
  rm -f -- "$base/.log-div-ids"
fi

# The CLI reads the same absolute settings path as the loader. Its path is
# enough to validate the prepare stamp; the helper is only executed from the
# slow path, after its owner and mode are checked.
helper="$HOME/.local/bin/discord-phoenix-quiet"
if [ ! -x "$helper" ]; then
  helper=$(command -v discord-phoenix-quiet 2>/dev/null) || helper=
fi
config_base=${XDG_CONFIG_HOME:-}
case "$config_base" in
  /*) ;;
  *) config_base="$HOME/.config" ;;
esac
config_file=${QUIET_CONFIG:-$config_base/discord-phoenix/quiet.json}
case "$config_file" in
  /*) ;;
  *) config_file="$config_base/discord-phoenix/quiet.json" ;;
esac
prefs="$data/device_prefs.json"
backup="$data/device_prefs.json.pre-performance"
stamp="$data/.prepare-stamp"
profiles=0
for profile in "$data/store"/*; do
  [ -d "$profile" ] && profiles=$((profiles + 1))
done
migration_pending=0
if [ -d "$data/store" ]; then
  for profile in "$data/store"/*; do
    [ -d "$profile" ] || continue
    [ -e "$profile/.server-tags-v4" ] || { migration_pending=1; break; }
  done
fi

# A current stamp means there is no maintenance to do, so the warm path can
# skip the client scan and the cleanup. The marker scan above stays cheap and
# keeps a renamed profile from passing on the old profile's markers.
prepare_run=1
cfg_sum=missing
prefs_sum=missing
helper_sum=missing
if command -v cksum >/dev/null 2>&1; then
  # One stat for the prepare state; parse by path so a missing optional file
  # does not shift the others.
  state_meta=$(LC_ALL=C stat -c '%n|%u %a %F' -- "$prefs" "$backup" "$stamp" "$data" 2>/dev/null) || state_meta=
  prefs_meta= backup_meta= stamp_meta= data_meta=
  while IFS='|' read -r meta_path meta_rest; do
    case "$meta_path" in
      "$prefs") prefs_meta=$meta_rest ;;
      "$backup") backup_meta=$meta_rest ;;
      "$stamp") stamp_meta=$meta_rest ;;
      "$data") data_meta=$meta_rest ;;
    esac
  done <<EOF
$state_meta
EOF
  cfg_ok=0
  prefs_ok=0
  helper_ok=0
  if [ -f "$config_file" ] && [ ! -L "$config_file" ]; then cfg_ok=1; fi
  if [ -f "$prefs" ] && [ ! -L "$prefs" ]; then prefs_ok=1; fi
  if [ -f "$helper" ] && [ ! -L "$helper" ]; then helper_ok=1; fi
  if [ "$cfg_ok" = 1 ] && [ "$prefs_ok" = 1 ] && [ "$helper_ok" = 1 ]; then
    sums=$(cksum -- "$config_file" "$prefs" "$helper" 2>/dev/null) || sums=
    sum1= sum2= sum3= sum4=
    {
      IFS= read -r sum1 || sum1=
      IFS= read -r sum2 || sum2=
      IFS= read -r sum3 || sum3=
      IFS= read -r sum4 || sum4=
    } <<EOF
$sums
EOF
    if [ -n "$sum1" ] && [ -n "$sum2" ] && [ -n "$sum3" ] && [ -z "$sum4" ] &&
       [ "${sum1#* }" != "$sum1" ] &&
       [ "${sum2#* }" != "$sum2" ] &&
       [ "${sum3#* }" != "$sum3" ]; then
      cfg_sum=${sum1%% *}
      rest=${sum1#* }
      cfg_sum="$cfg_sum ${rest%% *}"
      prefs_sum=${sum2%% *}
      rest=${sum2#* }
      prefs_sum="$prefs_sum ${rest%% *}"
      helper_sum=${sum3%% *}
      rest=${sum3#* }
      helper_sum="$helper_sum ${rest%% *}"
    fi
    case "$cfg_sum" in
      [0-9]*' '[0-9]*) ;;
      *) cfg_sum=missing ;;
    esac
    case "$prefs_sum" in
      [0-9]*' '[0-9]*) ;;
      *) prefs_sum=missing ;;
    esac
    case "$helper_sum" in
      [0-9]*' '[0-9]*) ;;
      *) helper_sum=missing ;;
    esac
  fi
  # Fall back per file for a missing, symlinked, unreadable or ambiguous
  # input; the single call is the common path.
  if [ "$cfg_ok" = 1 ] && [ "$cfg_sum" = missing ]; then
    cfg_sum=$(cksum < "$config_file" 2>/dev/null) || cfg_sum=missing
  fi
  if [ "$prefs_ok" = 1 ] && [ "$prefs_sum" = missing ]; then
    prefs_sum=$(cksum < "$prefs" 2>/dev/null) || prefs_sum=missing
  fi
  if [ "$helper_ok" = 1 ] && [ "$helper_sum" = missing ]; then
    helper_sum=$(cksum < "$helper" 2>/dev/null) || helper_sum=missing
  fi
  prefs_mode=1
  if [ -n "$prefs_meta" ]; then
    case "$prefs_meta" in
      "$euid 600 "*) ;;
      *) prefs_mode=0 ;;
    esac
  fi
  backup_mode=1
  if [ -n "$backup_meta" ]; then
    case "$backup_meta" in
      "$euid 600 "*) ;;
      *) backup_mode=0 ;;
    esac
  fi
  if [ "$migration_pending" = 0 ] &&
     [ "$prefs_mode" = 1 ] && [ "$backup_mode" = 1 ] &&
     dir_meta "$data_meta" && file_meta "$stamp_meta" && [ ! "$helper" -nt "$stamp" ]; then
    stamp_version= stamp_helper= stamp_config= stamp_prefs= stamp_profiles=
    markers_ok=1
    while IFS= read -r line; do
      case "$line" in
        version=*) stamp_version=${line#version=} ;;
        helper=*) stamp_helper=${line#helper=} ;;
        config=*) stamp_config=${line#config=} ;;
        prefs=*) stamp_prefs=${line#prefs=} ;;
        profiles=*) stamp_profiles=${line#profiles=} ;;
        marker=*) marker_path=${line#marker=};
           [ -f "$marker_path" ] && [ ! -L "$marker_path" ] || markers_ok=0 ;;
        cache=*) cache_file=${line#cache=}/cache.sqlite;
           { [ -f "$cache_file" ] && [ ! -L "$cache_file" ]; } || markers_ok=0 ;;
        nocache=*) cache_file=${line#nocache=}/cache.sqlite;
           { [ ! -e "$cache_file" ] && [ ! -L "$cache_file" ]; } || markers_ok=0 ;;
      esac
    done < "$stamp"
    if [ "$stamp_version" = 1 ] && [ "$stamp_helper" = "$helper_sum" ] &&
       [ "$stamp_config" = "$cfg_sum" ] && [ "$stamp_prefs" = "$prefs_sum" ] &&
       [ "$stamp_profiles" = "$profiles" ] && [ "$markers_ok" = 1 ]; then
      prepare_run=0
    fi
  fi
fi

if [ "$prepare_run" = 1 ]; then
  # Count only a running app binary. The launcher script itself also has the
  # process name `discord-phoenix`, so pgrep alone always sees one client.
  client_running() {
    for pid in $(pgrep -u "$euid" -x discord-phoenix 2>/dev/null); do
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
  if [ "$running" = 0 ] && [ "$base_safe" = 1 ]; then
    if dir_safe "$data"; then
      for d in "$data/crashes" "$data/voice-logs"; do
        if dir_safe "$d"; then
          find "$d" -mindepth 1 -maxdepth 1 -exec rm -rf -- {} + 2>/dev/null || true
        fi
      done
      rm -f -- "$data/perf-run.json"
    fi
  fi

  # Perform file maintenance before exporting LD_PRELOAD, so Python never maps
  # the loader. Validate the helper's owner and mode before executing it.
  safe_helper=0
  helper_dir=${helper%/*}
  if [ -n "$helper" ] && [ -x "$helper" ] &&
     file_safe "$helper" allow-root && dir_safe "$helper_dir" allow-root; then
    safe_helper=1
  fi
  if [ "$running" = 0 ] && [ -x /usr/bin/python3 ] && [ "$safe_helper" = 1 ]; then
    /usr/bin/python3 -I "$helper" _prepare "$data" "$running" stamp \
      "$helper_sum" >/dev/null 2>&1 || true
  fi
fi

export XDG_DATA_HOME="$base"
export XDG_CACHE_HOME="$base/cache"
export LIBDISCORD_DATA_DIR="$data"
export SLEEPY_LOG_PATH="${SLEEPY_LOG_PATH:-/dev/null}"
export DISCORD_DESKTOP_CRASH_REPORTS="${DISCORD_DESKTOP_CRASH_REPORTS:-0}"
# Match the allocator and diagnostic environment used by the native build.
export MALLOC_ARENA_MAX="${MALLOC_ARENA_MAX:-2}"
export MALLOC_MMAP_THRESHOLD_="${MALLOC_MMAP_THRESHOLD_:-131072}"
export MALLOC_TRIM_THRESHOLD_="${MALLOC_TRIM_THRESHOLD_:-131072}"
export MALLOC_TOP_PAD_="${MALLOC_TOP_PAD_:-65536}"
default_log="error,discord_desktop_voice::voice::video=error,"
default_log="${default_log}discord_desktop_platform::frames=error,"
default_log="${default_log}golive_diag=error,media_engine=error,libdave=error,"
default_log="${default_log}dave=error,video_jitter=warn,"
default_log="${default_log}video_pipeline=error,cros_codecs=error,"
default_log="${default_log}libdiscord_voice=error"
export RUST_LOG="${RUST_LOG:-$default_log}"
export LD_PRELOAD="$libdir/libphoenix.so${LD_PRELOAD:+:$LD_PRELOAD}"

# One-shot local panic capture. This never starts or uploads the crash
# handler; it only keeps the app's own stderr and Rust backtrace.
if [ -e "$base/.log-app-stderr" ] && [ ! -L "$base/.log-app-stderr" ]; then
  app_stderr="$base/app-stderr.log"
  if [ ! -L "$app_stderr" ] &&
     { [ ! -e "$app_stderr" ] || file_safe "$app_stderr"; } &&
     (umask 077 && : >>"$app_stderr") 2>/dev/null; then
    chmod 600 "$app_stderr" 2>/dev/null || true
    rm -f -- "$base/.log-app-stderr"
    export RUST_BACKTRACE=full
    if [ "$SLEEPY_LOG_PATH" = /dev/null ]; then
      export SLEEPY_LOG_PATH="$base/quiet.log"
    fi
    exec "$root/usr/bin/discord-phoenix" --secrets file --in-window-popups "$@" >/dev/null 2>>"$app_stderr"
  fi
fi

if [ "${QUIET_STDERR:-}" = 1 ]; then
  exec "$root/usr/bin/discord-phoenix" --secrets file --in-window-popups "$@"
fi
exec "$root/usr/bin/discord-phoenix" --secrets file --in-window-popups "$@" >/dev/null 2>&1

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

if [ ! -x "$root/usr/bin/discord-phoenix" ]; then
  echo "discord-phoenix: missing $root/usr/bin/discord-phoenix" >&2
  exit 1
fi
if [ ! -f "$libdir/libphoenix.so" ]; then
  echo "discord-phoenix: missing $libdir/libphoenix.so" >&2
  exit 1
fi

umask 077
mkdir -p "$base" "$base/cache"

running=0
escaped_root=$(printf '%s' "$root" | sed 's/[.]/\\./g')
if ! command -v pgrep >/dev/null 2>&1; then
  running=1
elif pgrep -f -- "^$escaped_root/usr/bin/discord-phoenix" >/dev/null 2>&1; then
  running=1
fi
if [ "$running" = 0 ]; then
  # Clear old crash envelopes, voice logs and the benchmark record. New opens
  # for these paths are redirected to /dev/null by the loader.
  for d in "$base/discord-phoenix/crashes" "$base/discord-phoenix/voice-logs"; do
    if [ -d "$d" ] && [ ! -L "$d" ]; then
      find "$d" -mindepth 1 -maxdepth 1 -exec rm -rf {} + 2>/dev/null || true
    fi
  done
  rm -f "$base/discord-phoenix/perf-run.json"

  # Enable the six Performance settings once. The app reads device_prefs.json
  # at startup, so this runs before exec; the write is atomic and only happens
  # when a value changes.
  perfs="$base/discord-phoenix/device_prefs.json"
  if [ -f "$perfs" ] && [ -x /usr/bin/python3 ] &&
     ! grep -q '"desktop.performance"' "$perfs"; then
    /usr/bin/python3 -I - "$perfs" <<'PY'
import json, os, shutil, sys, tempfile

path = sys.argv[1]
try:
    with open(path, encoding='utf-8') as f:
        prefs = json.load(f)
except Exception:
    sys.exit(0)

if 'desktop.performance' in prefs:
    sys.exit(0)
shutil.copy2(path, path + '.pre-performance')
prefs['desktop.performance'] = json.dumps({
    'freeze_media': True, 'plain_names': True, 'flat_effects': True,
    'calm_loops': True, 'small_caches': True, 'no_prefetch': True,
}, separators=(',', ':'))
fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix='.device_prefs.')
try:
    os.fchmod(fd, 0o600)
    with os.fdopen(fd, 'w', encoding='utf-8') as f:
        json.dump(prefs, f, separators=(',', ':'))
        f.write('\n')
    os.replace(tmp, path)
except Exception:
    try:
        os.unlink(tmp)
    except OSError:
        pass
PY
  fi
  chmod 600 "$perfs" "$perfs.pre-performance" 2>/dev/null || true
fi

export XDG_DATA_HOME="$base"
export XDG_CACHE_HOME="$base/cache"
export LIBDISCORD_DATA_DIR="$base/discord-phoenix"
export SLEEPY_LOG_PATH="${SLEEPY_LOG_PATH:-/dev/null}"
# Match the allocator and diagnostic environment used by the native build.
export MALLOC_ARENA_MAX=2
export MALLOC_MMAP_THRESHOLD_=131072
export MALLOC_TRIM_THRESHOLD_=131072
export MALLOC_TOP_PAD_=65536
export RUST_LOG="${RUST_LOG:-error,discord_desktop_voice::voice::video=error,discord_desktop_platform::frames=error,golive_diag=error,media_engine=error,libdave=error,dave=error,video_jitter=warn,video_pipeline=error,cros_codecs=error,libdiscord_voice=error}"
export LD_PRELOAD="$libdir/libphoenix.so${LD_PRELOAD:+:$LD_PRELOAD}"

quiet=${QUIET_CONFIG:-${XDG_CONFIG_HOME:-$HOME/.config}/discord-phoenix/quiet.json}
if [ -f "$quiet" ] && grep -Eq -- '"excludeH265"[[:space:]]*:[[:space:]]*true' "$quiet"; then
  export LIBDISCORD_VIDEO_DENY_CODECS="H265"
fi

if [ "${QUIET_STDERR:-}" = 1 ]; then
  exec "$root/usr/bin/discord-phoenix" --secrets file "$@"
fi
exec "$root/usr/bin/discord-phoenix" --secrets file "$@" >/dev/null 2>&1

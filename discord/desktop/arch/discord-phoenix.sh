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
quiet=${QUIET_CONFIG:-${XDG_CONFIG_HOME:-$HOME/.config}/discord-phoenix/quiet.json}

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

  # Older caches keep server and clan tag fields that the loader now strips
  # from new traffic. Remove those fields once, before the app opens the
  # cache. The setting is checked so turning Server tags off keeps them.
  marker="$base/discord-phoenix/.server-tags-v2"
  if [ ! -e "$marker" ] && [ -d "$base/discord-phoenix/store" ] &&
     [ -x /usr/bin/python3 ] &&
     { [ ! -f "$quiet" ] ||
       ! grep -Eq -- '"serverTags"[[:space:]]*:[[:space:]]*false' "$quiet"; }; then
    /usr/bin/python3 -I - "$base/discord-phoenix/store" "$marker" >/dev/null 2>&1 <<'PY'
import glob, json, os, sqlite3, sys

store, marker = sys.argv[1], sys.argv[2]
if os.path.exists(marker):
    sys.exit(0)
keys = {"primary_guild", "guild_tag", "clan_tag", "clan_tag_update"}
tables = (
    "meta",
    "users",
    "members",
    "messages",
    "guilds",
    "relationships",
    "channels",
)


def tag_feature(value):
    return isinstance(value, str) and value[:10].lower() == "guild_tags"


def clean(value, depth=0):
    changed = False
    if depth > 32:
        return value, False
    if isinstance(value, dict):
        for key in list(value):
            if key in keys:
                del value[key]
                changed = True
                continue
            if key == "features" and isinstance(value[key], list):
                before = len(value[key])
                value[key] = [item for item in value[key] if not tag_feature(item)]
                changed = changed or len(value[key]) != before
            _, sub = clean(value[key], depth + 1)
            changed = changed or sub
    elif isinstance(value, list):
        for item in value:
            _, sub = clean(item, depth + 1)
            changed = changed or sub
    return value, changed


ok = True
for path in glob.glob(os.path.join(store, "*", "cache.sqlite")):
    try:
        con = sqlite3.connect(path, timeout=5)
        con.execute("PRAGMA busy_timeout=5000")
        for table in tables:
            try:
                rows = con.execute(
                    f"SELECT k, v FROM {table} "
                    "WHERE CAST(v AS TEXT) LIKE '%primary_guild%' "
                    "OR CAST(v AS TEXT) LIKE '%guild_tag%' "
                    "OR CAST(v AS TEXT) LIKE '%clan_tag%'"
                ).fetchall()
            except sqlite3.DatabaseError:
                continue
            updates = []
            for key, value in rows:
                if isinstance(value, str):
                    text = value
                elif isinstance(value, (bytes, bytearray)):
                    try:
                        text = bytes(value).decode("utf-8")
                    except UnicodeDecodeError:
                        continue
                else:
                    continue
                try:
                    parsed = json.loads(text)
                except Exception:
                    continue
                parsed, changed = clean(parsed)
                if changed:
                    updates.append(
                        (
                            json.dumps(
                                parsed, separators=(",", ":"), ensure_ascii=False
                            ).encode(),
                            key,
                        )
                    )
            if updates:
                con.executemany(f"UPDATE {table} SET v = ? WHERE k = ?", updates)
        con.commit()
        con.close()
    except Exception:
        ok = False
if ok:
    try:
        fd = os.open(marker, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        os.write(fd, b"1\n")
        os.close(fd)
    except OSError:
        pass
PY
  fi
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

if [ -f "$quiet" ] && grep -Eq -- '"excludeH265"[[:space:]]*:[[:space:]]*true' "$quiet"; then
  export LIBDISCORD_VIDEO_DENY_CODECS="H265"
fi

if [ "${QUIET_STDERR:-}" = 1 ]; then
  exec "$root/usr/bin/discord-phoenix" --secrets file "$@"
fi
exec "$root/usr/bin/discord-phoenix" --secrets file "$@" >/dev/null 2>&1

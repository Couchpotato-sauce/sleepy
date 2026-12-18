#!/usr/bin/env python3
"""Read and change the native quiet filters' settings.

The loader reloads quiet.json while Discord runs. These keys and startup
patches take effect on the next launch: fakenitro.streamQualityBypass,
declutter.composerButtons, declutter.serverTags, declutter.serverBoost,
declutter.profileDecorations and declutter.profileDividers.

    discord-phoenix-quiet list
    discord-phoenix-quiet get declutter.quests
    discord-phoenix-quiet set declutter.quests off
    discord-phoenix-quiet toggle silentTyping
    discord-phoenix-quiet set extras.silencedUsers "123456789012345678"
    discord-phoenix-quiet path
"""

import fcntl
import json
import os
import stat
import sys
from contextlib import closing
from pathlib import Path

DEFAULTS = {
    "declutter": {
        "profileDecorations": True,
        "serverTags": True,
        "avatarDecorations": True,
        "nameplates": True,
        "profileEffects": True,
        "profileFrames": True,
        "displayNameStyles": True,
        "boostInfo": True,
        "quests": True,
        "orbs": True,
        "promotions": True,
        "shop": True,
        "promoRows": True,
        "composerButtons": True,
        "staffTag": True,
        "serverBoost": True,
        "serverShop": True,
        "voiceSummary": True,
        "profileDividers": True,
    },
    "notrack": {"disableAnalytics": True, "allowBadgeTracking": False},
    "clearUrls": True,
    "sortGuildChannels": False,
    "hideActiveNow": True,
    "silentTyping": True,
    "fixEmbeds": {
        "enabled": True,
        "twitter": True,
        "twitterDomain": "fixupx.com",
        "instagram": True,
        "instagramDomain": "kkinstagram.com",
        "tiktok": True,
        "tiktokDomain": "tnktok.com",
        "customRules": "",
    },
    "extras": {
        "silencedUsers": "",
        "blockedStickers": "",
    },
    "fakenitro": {
        "streamQualityBypass": True,
    },
    "hideCounts": {
        "friendRequests": True,
    },
    "systemFont": True,
}


def config_path() -> Path:
    override = os.environ.get("QUIET_CONFIG")
    if override and os.path.isabs(override):
        return Path(override)
    base = os.environ.get("XDG_CONFIG_HOME")
    if base and os.path.isabs(base):
        return Path(base) / "discord-phoenix" / "quiet.json"
    home = Path.home()
    if not home.is_absolute():
        raise SystemExit("unsafe HOME: not an absolute path")
    return home / ".config" / "discord-phoenix" / "quiet.json"


def load(path: Path) -> dict:
    try:
        return read_json(path)
    except FileNotFoundError:
        return json.loads(json.dumps(DEFAULTS))
    except (OSError, ValueError, RecursionError) as error:
        raise SystemExit(f"{path}: expected a small, user-owned JSON object") from error


def _read_json(path: Path):
    limit = 1 << 20
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as file:
        info = os.fstat(file.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid()
                or info.st_mode & 0o022 or info.st_size > limit):
            raise ValueError("not a small user-owned regular file")
        data = file.read(limit + 1)
        if len(data) > limit:
            raise ValueError("file grew during read")
        value = json.loads(data.decode("utf-8"))
        if not isinstance(value, dict):
            raise ValueError("JSON root is not an object")
        return value, info.st_mode


def read_json(path: Path) -> dict:
    value, _ = _read_json(path)
    return value


def server_tags(config: dict) -> bool:
    """Read the canonical key or the legacy key if the canonical key is absent."""
    declutter = config.get("declutter", {})
    if not isinstance(declutter, dict):
        raise ValueError("declutter is not an object")
    for key in ("serverTags", "clanTags"):
        value = declutter.get(key)
        if value is not None:
            if not isinstance(value, bool):
                raise ValueError("tag setting is not a boolean")
            return value
    return True


def save(path: Path, config: dict) -> None:
    import tempfile

    parent = path.parent
    if not parent.exists():
        parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    if parent.is_symlink() or not owned_path(parent, stat.S_ISDIR):
        raise ValueError("unsafe settings directory")
    text = json.dumps(config, indent=2) + "\n"
    # mkstemp creates a fresh 0600 file; chmod after writing would leave a
    # short window and would follow a planted .tmp symlink.
    fd, name = tempfile.mkstemp(prefix="quiet.", dir=path.parent)
    try:
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "w", encoding="utf-8") as file:
            file.write(text)
            file.flush()
            os.fsync(file.fileno())
        os.replace(name, path)
    except BaseException:
        try:
            os.unlink(name)
        except FileNotFoundError:
            pass
        raise


_TAG_FIELDS = {"guild_tag", "clan_tag", "clan_tag_update"}
_CACHE_TABLES = ("meta", "users", "members", "messages", "guilds", "relationships", "channels")


def clear_tags(value) -> bool:
    """Clear tag fields without editing message text or unrelated features."""
    changed = False
    if isinstance(value, dict):
        if value.get("primary_guild") is not None:
            value["primary_guild"] = None
            changed = True
        for key in _TAG_FIELDS.intersection(value):
            del value[key]
            changed = True
        features = value.get("features")
        if isinstance(features, list):
            keep = [item for item in features if not (
                isinstance(item, str) and item.lower().split("_", 2)[:2] == ["guild", "tags"]
            )]
            if len(keep) != len(features):
                value["features"] = keep
                changed = True
        for child in value.values():
            changed = clear_tags(child) or changed
    elif isinstance(value, list):
        for child in value:
            changed = clear_tags(child) or changed
    return changed


def profile_decorations(config: dict) -> bool:
    """Whether the decoration master switch is on (default true)."""
    declutter = config.get("declutter", {})
    if not isinstance(declutter, dict):
        return True
    value = declutter.get("profileDecorations")
    return value if isinstance(value, bool) else True


def decoration_kinds(config: dict) -> set:
    """The decoration families enabled by the flat settings."""
    if not profile_decorations(config):
        return set()
    declutter = config.get("declutter", {})
    if not isinstance(declutter, dict):
        declutter = {}

    def enabled(key: str) -> bool:
        value = declutter.get(key)
        return value if isinstance(value, bool) else True

    kinds = set()
    if enabled("avatarDecorations"):
        kinds.add("avatar")
    if enabled("nameplates"):
        kinds.add("nameplate")
    if enabled("profileEffects"):
        kinds.add("effect")
    if enabled("profileFrames"):
        kinds.add("frame")
    if enabled("displayNameStyles"):
        kinds.add("display")
    # Banners follow the decoration master switch.
    kinds.add("banner")
    return kinds


def _cosmetic_key(key: str, kinds: set) -> bool:
    if not isinstance(key, str):
        return False
    if "banner" in kinds and key in {"banner", "banner_color", "banner_url"}:
        return True
    if "avatar" in kinds and key.startswith("avatar_decoration"):
        return True
    if key == "collectibles" and ({"nameplate", "frame"} & kinds):
        return True
    if "nameplate" in kinds and key.startswith("nameplate"):
        return True
    if "effect" in kinds and (key.startswith("profile_effect") or key == "theme_colors"):
        return True
    if "frame" in kinds and key.startswith("profile_frame"):
        return True
    if "display" in kinds and key.startswith("display_name_style"):
        return True
    return False


def clear_decorations(value, kinds: set) -> bool:
    """Remove decoration, banner and animated-effect fields from cached data."""
    if not kinds:
        return False
    changed = False
    if isinstance(value, dict):
        for key in list(value):
            if _cosmetic_key(key, kinds):
                del value[key]
                changed = True
            else:
                changed = clear_decorations(value[key], kinds) or changed
    elif isinstance(value, list):
        for child in value:
            changed = clear_decorations(child, kinds) or changed
    return changed


def migrate_decorations(data: Path, config: dict) -> None:
    store = data / "store"
    if not store.is_dir() or not owned_path(store, stat.S_ISDIR):
        return
    kinds = decoration_kinds(config)
    if not kinds:
        return
    import sqlite3

    for folder in store.iterdir():
        if not owned_path(folder, stat.S_ISDIR):
            continue
        path = folder / "cache.sqlite"
        marker = folder / ".decorations-v3"
        if marker.exists() or marker.is_symlink():
            continue
        try:
            if not owned_path(path, stat.S_ISREG):
                continue
        except FileNotFoundError:
            continue
        with closing(sqlite3.connect(
            path.as_uri() + "?mode=rw", uri=True, timeout=1,
        )) as db, db:
            db.execute("PRAGMA trusted_schema=OFF")
            db.execute("BEGIN IMMEDIATE")
            tables = {
                row[0] for row in db.execute(
                    "SELECT name FROM sqlite_schema WHERE type='table'",
                )
            }
            for table in _CACHE_TABLES:
                if table not in tables:
                    continue
                after = None
                while True:
                    position = "k IS NOT NULL" if after is None else "k > ?"
                    parameters = () if after is None else (after,)
                    rows = db.execute(
                        f"SELECT k, v FROM {table} WHERE {position} "
                        "AND length(CAST(v AS BLOB)) <= ? AND ("
                        "instr(CAST(v AS TEXT), 'avatar_decoration') "
                        "OR instr(CAST(v AS TEXT), 'nameplate') "
                        "OR instr(CAST(v AS TEXT), 'profile_effect') "
                        "OR instr(CAST(v AS TEXT), 'profile_frame') "
                        "OR instr(CAST(v AS TEXT), 'theme_colors') "
                        "OR instr(CAST(v AS TEXT), 'display_name_style') "
                        "OR instr(CAST(v AS TEXT), 'collectibles') "
                        "OR instr(CAST(v AS TEXT), 'banner') "
                        "OR instr(CAST(v AS TEXT), char(92) || 'u')) ORDER BY k LIMIT 1",
                        (*parameters, 16 << 20),
                    ).fetchall()
                    if not rows:
                        break
                    after = rows[-1][0]
                    for key, value in rows:
                        if not isinstance(value, (str, bytes)):
                            continue
                        try:
                            parsed = json.loads(value)
                            if not clear_decorations(parsed, kinds):
                                continue
                            updated = json.dumps(parsed, separators=(",", ":"))
                        except (ValueError, RecursionError):
                            continue
                        db.execute(f"UPDATE {table} SET v=? WHERE k=?", (
                            updated.encode() if isinstance(value, bytes) else updated, key,
                        ))
        write_marker(marker)


def purge_cosmetic_media(data: Path, config: dict) -> None:
    """Drop the cached images that still carry decorations and banners.

    The media cache keys entries by asset identity, not by the request URL, so
    a URL that the loader broke can still be served from an entry fetched
    before the patch. One start without that cache is the only way to make
    the broken URLs take effect. The cache is rebuilt on demand.
    """
    if not profile_decorations(config):
        return
    marker = data / ".cosmetics-media-v1"
    if marker.exists() or marker.is_symlink():
        return
    media = data / "media"
    public = media / "public"
    accounts = media / "accounts"
    # Checking only a small/large leaf would follow a symlink at media or
    # public and could delete files outside this cache.
    for parent in (media, public, accounts):
        try:
            if not owned_path(parent, stat.S_ISDIR):
                return
        except FileNotFoundError:
            pass
    folders = [public / "small", public / "large"]
    if accounts.is_dir():
        for account in accounts.iterdir():
            if owned_path(account, stat.S_ISDIR):
                folders.append(account / "small")
                folders.append(account / "large")
    removed = 0
    failed = 0
    for folder in folders:
        try:
            if not owned_path(folder, stat.S_ISDIR):
                continue
        except FileNotFoundError:
            continue
        with os.scandir(folder) as entries:
            for entry in entries:
                if entry.name.endswith(".refs"):
                    continue
                try:
                    if entry.is_symlink():
                        continue
                    info = entry.stat(follow_symlinks=False)
                except OSError:
                    failed += 1
                    continue
                if not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid():
                    continue
                try:
                    os.unlink(entry.path)
                    removed += 1
                except OSError:
                    failed += 1
    # An entry we could not inspect or unlink would keep painting from the
    # asset-identity cache. Leave the marker absent so the next idle launch
    # retries instead of declaring a partial purge complete.
    if failed:
        return
    fd = os.open(marker, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    try:
        os.write(fd, f"{removed}\n".encode("ascii"))
    finally:
        os.close(fd)


def owned_path(path: Path, kind) -> bool:
    info = path.lstat()
    return kind(info.st_mode) and info.st_uid == os.geteuid() and not info.st_mode & 0o022


def marker_ok(path: Path) -> bool:
    try:
        return owned_path(path, stat.S_ISREG)
    except FileNotFoundError:
        return False


def write_marker(marker: Path) -> None:
    """Create a completion marker without following or replacing a symlink."""
    fd = os.open(
        marker, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600,
    )
    try:
        os.write(fd, b"1\n")
    finally:
        os.close(fd)


def migrate_tags(data: Path) -> None:
    store = data / "store"
    if not store.is_dir() or not owned_path(store, stat.S_ISDIR):
        return
    import sqlite3

    for folder in store.iterdir():
        if not owned_path(folder, stat.S_ISDIR):
            continue
        path = folder / "cache.sqlite"
        marker = folder / ".server-tags-v4"
        if marker.exists() or marker.is_symlink():
            continue
        try:
            if not owned_path(path, stat.S_ISREG):
                continue
        except FileNotFoundError:
            continue
        with closing(sqlite3.connect(
            path.as_uri() + "?mode=rw", uri=True, timeout=1,
        )) as db, db:
            db.execute("PRAGMA trusted_schema=OFF")
            db.execute("BEGIN IMMEDIATE")
            tables = {
                row[0] for row in db.execute(
                    "SELECT name FROM sqlite_schema WHERE type='table'",
                )
            }
            for table in _CACHE_TABLES:
                if table not in tables:
                    continue
                after = None
                while True:
                    # Close the SELECT before writing to the same table. The
                    # store uses a unique key; walk it in small batches.
                    position = "k IS NOT NULL" if after is None else "k > ?"
                    parameters = () if after is None else (after,)
                    rows = db.execute(
                        f"SELECT k, v FROM {table} WHERE {position} "
                        "AND length(CAST(v AS BLOB)) <= ? AND ("
                        "instr(CAST(v AS TEXT), 'primary_guild') OR instr(CAST(v AS TEXT), 'guild_tag') "
                        "OR instr(CAST(v AS TEXT), 'clan_tag') OR instr(CAST(v AS TEXT), 'features') "
                        "OR instr(CAST(v AS TEXT), char(92) || 'u')) ORDER BY k LIMIT 1",
                        (*parameters, 16 << 20),
                    ).fetchall()
                    if not rows:
                        break
                    after = rows[-1][0]
                    for key, value in rows:
                        if not isinstance(value, (str, bytes)):
                            continue
                        try:
                            parsed = json.loads(value)
                            if not clear_tags(parsed):
                                continue
                            updated = json.dumps(parsed, separators=(",", ":"))
                        except (ValueError, RecursionError):
                            continue
                        db.execute(f"UPDATE {table} SET v=? WHERE k=?", (
                            updated.encode() if isinstance(value, bytes) else updated, key,
                        ))
        write_marker(marker)


def _tighten_private(path: Path) -> None:
    """Set an existing regular file owned by this user to 0600 without
    following a symlink or blocking on a FIFO."""
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC)
    except OSError:
        return
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid():
            return
        if stat.S_IMODE(info.st_mode) != 0o600:
            try:
                os.fchmod(fd, 0o600)
            except OSError:
                pass
    finally:
        os.close(fd)


def enable_performance(data: Path) -> None:
    path = data / "device_prefs.json"
    prefs, _mode = _read_json(path)
    # Imported preferences and older backups may predate the 0600 default.
    _tighten_private(path)
    backup = path.with_suffix(".json.pre-performance")
    _tighten_private(backup)
    field = "desktop.performance"
    desired = dict.fromkeys((
        "plain_names", "flat_effects", "calm_loops", "small_caches", "no_prefetch",
    ), True)
    # Animated emojis break or disappear when Discord freezes media, so the
    # performance mode keeps the other five switches and leaves that one off.
    desired["freeze_media"] = False
    # Other keys an update added stay as they are. The first pass saves the
    # untouched preferences once.
    if field in prefs:
        current = {}
        if isinstance(prefs.get(field), str):
            try:
                parsed = json.loads(prefs[field])
                if isinstance(parsed, dict):
                    current = parsed
            except (ValueError, RecursionError):
                pass
        merged = {**current, **desired}
        if merged != current:
            if not backup.exists():
                save(backup, prefs)
            prefs[field] = json.dumps(merged, separators=(",", ":"))
            save(path, prefs)
    elif not backup.exists():
        save(backup, prefs)
        prefs[field] = json.dumps(desired, separators=(",", ":"))
        save(path, prefs)


_CKSUM_TABLE = None


def _cksum_table():
    global _CKSUM_TABLE
    if _CKSUM_TABLE is None:
        table = []
        for index in range(256):
            crc = index << 24
            for _ in range(8):
                crc = (
                    ((crc << 1) ^ 0x04C11DB7)
                    if crc & 0x80000000
                    else (crc << 1)
                ) & 0xFFFFFFFF
            table.append(crc)
        _CKSUM_TABLE = tuple(table)
    return _CKSUM_TABLE


def file_sum(path: Path) -> str:
    """The launcher's `cksum < file` value, or "missing"."""
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    except OSError:
        return "missing"
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_size > 1 << 20:
            return "missing"
        with os.fdopen(fd, "rb") as file:
            fd = -1
            data = file.read(1 << 20)
    except OSError:
        return "missing"
    finally:
        if fd >= 0:
            os.close(fd)
    table = _cksum_table()
    crc = 0
    for byte in data:
        crc = ((crc << 8) & 0xFFFFFFFF) ^ table[((crc >> 24) ^ byte) & 0xFF]
    length = len(data)
    remaining = length
    while remaining:
        crc = ((crc << 8) & 0xFFFFFFFF) ^ table[((crc >> 24) ^ (remaining & 0xFF)) & 0xFF]
        remaining >>= 8
    return f"{crc ^ 0xFFFFFFFF} {length}"


def profile_state(data: Path):
    """Return (profiles, cache profiles, cache-less profiles), or None."""
    store = data / "store"
    if not store.is_dir():
        if store.exists() or store.is_symlink():
            return None
        return 0, [], []
    if not owned_path(store, stat.S_ISDIR):
        return None
    profiles = 0
    caches = []
    nocaches = []
    for folder in store.iterdir():
        if not folder.is_dir():
            continue
        profiles += 1
        if not owned_path(folder, stat.S_ISDIR):
            nocaches.append(str(folder))
            continue
        try:
            has_cache = owned_path(folder / "cache.sqlite", stat.S_ISREG)
        except FileNotFoundError:
            has_cache = False
        (caches if has_cache else nocaches).append(str(folder))
    return profiles, caches, nocaches


def prepare_markers(data: Path, config: dict):
    """Return (markers, profiles, caches, nocaches), or None."""
    state = profile_state(data)
    if state is None:
        return None
    profiles, caches, nocaches = state
    tags = server_tags(config)
    decorations = profile_decorations(config)
    markers = []
    for folder in caches:
        folder_path = Path(folder)
        if tags:
            marker = folder_path / ".server-tags-v4"
            if not marker_ok(marker):
                return None
            markers.append(str(marker))
        if decorations:
            marker = folder_path / ".decorations-v3"
            if not marker_ok(marker):
                return None
            markers.append(str(marker))
    if decorations:
        marker = data / ".cosmetics-media-v1"
        if not marker_ok(marker):
            return None
        markers.append(str(marker))
    return markers, profiles, caches, nocaches


def write_prepare_stamp(
    data: Path, profiles: int, markers, caches, nocaches,
    performance_only: bool = False, helper_sum=None,
) -> None:
    """Record a complete idle prepare for the launcher's fast path."""
    try:
        config_sum = file_sum(config_path())
    except (OSError, ValueError, SystemExit):
        return
    prefs_sum = file_sum(data / "device_prefs.json")
    if helper_sum is None:
        try:
            helper = Path(sys.argv[0])
            if not helper.is_absolute():
                helper = helper.resolve()
            helper_sum = file_sum(helper)
        except (OSError, RuntimeError, ValueError):
            helper_sum = "missing"
    lines = [
        "version=1",
        f"helper={helper_sum}",
        f"config={config_sum}",
        f"prefs={prefs_sum}",
        f"profiles={profiles}",
    ]
    if performance_only:
        lines.append("mode=performance")
    lines.extend(f"marker={marker}" for marker in markers)
    lines.extend(f"cache={folder}" for folder in caches)
    lines.extend(f"nocache={folder}" for folder in nocaches)
    stamp = data / ".prepare-stamp"
    for attempt in range(32):
        name = data / f".prepare-stamp.{os.getpid()}.{attempt}"
        try:
            fd = os.open(
                name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600,
            )
            break
        except FileExistsError:
            continue
        except OSError:
            return
    else:
        return
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as file:
            fd = -1
            file.write("\n".join(lines) + "\n")
        os.replace(name, stamp)
    except (OSError, UnicodeError):
        if fd >= 0:
            try:
                os.close(fd)
            except OSError:
                pass
        try:
            os.unlink(name)
        except OSError:
            pass


def clear_disabled_markers(data: Path, config: dict) -> None:
    """Drop stale markers so a later enable re-runs its cache migration."""
    tags = server_tags(config)
    decorations = profile_decorations(config)
    if tags and decorations:
        return
    try:
        owned = owned_path(data, stat.S_ISDIR) and owned_path(data / "store", stat.S_ISDIR)
    except FileNotFoundError:
        return
    if not owned:
        return
    for folder in (data / "store").iterdir():
        try:
            if not owned_path(folder, stat.S_ISDIR):
                continue
        except FileNotFoundError:
            continue
        for name, enabled in (
            (".server-tags-v4", tags),
            (".decorations-v3", decorations),
        ):
            if enabled:
                continue
            try:
                (folder / name).unlink()
            except OSError:
                pass
    if not decorations:
        try:
            (data / ".cosmetics-media-v1").unlink()
        except OSError:
            pass


def prepare(data: Path, idle: bool, stamp: bool = False, helper_sum=None) -> int:
    valid = True
    try:
        config = read_json(config_path())
    except FileNotFoundError:
        config = {}
    except (OSError, ValueError, RecursionError):
        # Keep device preferences working even when quiet.json needs repair,
        # but do not edit caches under an unknown tag setting.
        config = {}
        valid = False
    work = (idle and data.is_dir() and owned_path(data.parent, stat.S_ISDIR)
            and owned_path(data, stat.S_ISDIR))
    if work:
        # A run that does not finish must leave no stamp for the launcher.
        try:
            (data / ".prepare-stamp").unlink()
        except OSError:
            pass
        ok = True
        try:
            enable_performance(data)
        except (OSError, ValueError, RecursionError):
            ok = False
        try:
            if valid:
                clear_disabled_markers(data, config)
            if valid and server_tags(config):
                migrate_tags(data)
            if valid and profile_decorations(config):
                migrate_decorations(data, config)
                purge_cosmetic_media(data, config)
        except Exception:
            ok = False
            # Never print database errors: they can include values from a row.
            print("discord-phoenix: cache migration skipped or incomplete", file=sys.stderr)
        if ok:
            if valid:
                complete = prepare_markers(data, config)
                if complete is None:
                    ok = False
                elif stamp:
                    markers, profiles, caches, nocaches = complete
                    write_prepare_stamp(
                        data, profiles, markers, caches, nocaches,
                        helper_sum=helper_sum,
                    )
            elif stamp:
                state = profile_state(data)
                if state is not None:
                    profiles, caches, nocaches = state
                    write_prepare_stamp(
                        data, profiles, [], caches, nocaches,
                        performance_only=True, helper_sum=helper_sum,
                    )
    return 0


def walk(config: dict, dotted: str, create: bool = False):
    """Find the object that owns the last dotted part. A valid sparse file may
    omit a section the loader defaults; create those only for a write."""
    node = config
    parts = dotted.split(".")
    for index, part in enumerate(parts[:-1]):
        if not isinstance(node, dict):
            return None
        if part not in node:
            default = default_at(".".join(parts[:index + 1]))
            if not create or not isinstance(default, dict):
                return None
            node[part] = {}
        node = node[part]
    if not isinstance(node, dict):
        return None
    return node, parts[-1]


def default_at(dotted: str):
    """The default for a dotted key, so a key added after a config was
    written can still be set without hand-editing quiet.json."""
    node = DEFAULTS
    for part in dotted.split("."):
        if not isinstance(node, dict) or part not in node:
            return None
        node = node[part]
    return node


def coerce(old, raw: str, default=None):
    kind = default if default is not None and not isinstance(default, (dict, list)) else old
    if isinstance(kind, bool):
        lowered = raw.lower()
        if lowered in ("on", "true", "yes", "1"):
            return True
        if lowered in ("off", "false", "no", "0"):
            return False
        raise SystemExit(f"expected on/off, got {raw!r}")
    if isinstance(kind, (int, float)):
        try:
            return type(kind)(raw)
        except ValueError:
            raise SystemExit(f"expected a number, got {raw!r}")
    return raw


def main(argv: list[str]) -> int:
    path = config_path()
    if not argv or argv[0] in ("help", "-h", "--help"):
        print(__doc__.strip())
        return 0
    command = argv[0]
    if command == "path":
        print(path)
        return 0
    if command == "_prepare" and len(argv) in (3, 4, 5) and Path(argv[1]).is_absolute():
        stamp = len(argv) >= 4 and argv[3] == "stamp"
        helper_sum = argv[4] if len(argv) == 5 else None
        return prepare(Path(argv[1]), argv[2] == "0", stamp, helper_sum)
    if command in ("set", "toggle"):
        # Hold the same sibling lock as the in-app writer from read to replace.
        # The descriptor closes when this short-lived process exits.
        if path.parent.is_symlink():
            raise SystemExit("unsafe settings directory")
        path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
        parent_info = os.stat(path.parent, follow_symlinks=False)
        if (not stat.S_ISDIR(parent_info.st_mode)
                or parent_info.st_uid != os.geteuid()
                or parent_info.st_mode & 0o022):
            raise SystemExit("unsafe settings directory")
        lock = path.with_name(path.name + ".lock")
        try:
            fd = os.open(lock, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        except OSError as error:
            raise SystemExit(f"cannot lock settings: {error.strerror}") from error
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid()
                or info.st_mode & 0o022):
            raise SystemExit("unsafe settings lock file")
        fcntl.flock(fd, fcntl.LOCK_EX)
    config = load(path)
    # Normalize the legacy key before displaying or editing this switch.
    if len(argv) > 1 and argv[1] == "declutter.clanTags":
        raise SystemExit("use declutter.serverTags instead")
    if command == "list" or len(argv) > 1 and argv[1] == "declutter.serverTags":
        try:
            enabled = server_tags(config)
        except ValueError as error:
            raise SystemExit(str(error)) from error
        config.setdefault("declutter", {})["serverTags"] = enabled
        config["declutter"].pop("clanTags", None)
    if command == "list":
        print(json.dumps(config, indent=2))
        return 0
    if command == "get":
        if len(argv) != 2:
            raise SystemExit("usage: discord-phoenix-quiet get <key>")
        found = walk(config, argv[1])
        if found is None or found[1] not in found[0]:
            default = default_at(argv[1])
            if default is None or isinstance(default, dict):
                raise SystemExit(f"no setting named {argv[1]}")
            print(json.dumps(default) if isinstance(default, bool) else default)
            return 0
        node, leaf = found
        print(json.dumps(node[leaf]) if isinstance(node[leaf], bool) else node[leaf])
        return 0
    if command == "set":
        if len(argv) != 3:
            raise SystemExit("usage: discord-phoenix-quiet set <key> <value>")
        found = walk(config, argv[1], create=True)
        if found is None:
            raise SystemExit(f"no setting named {argv[1]}")
        node, leaf = found
        default = default_at(argv[1])
        if leaf in node and isinstance(node[leaf], (dict, list)):
            raise SystemExit(f"{argv[1]} is a section")
        if leaf not in node:
            if default is None or isinstance(default, dict):
                raise SystemExit(f"no setting named {argv[1]}")
            node[leaf] = default
        elif isinstance(default, dict):
            raise SystemExit(f"{argv[1]} is a section")
        node[leaf] = coerce(node[leaf], argv[2], default)
        save(path, config)
        value = json.dumps(node[leaf]) if isinstance(node[leaf], bool) else node[leaf]
        print(f"{argv[1]} = {value}")
        return 0
    if command == "toggle":
        if len(argv) != 2:
            raise SystemExit("usage: discord-phoenix-quiet toggle <key>")
        found = walk(config, argv[1], create=True)
        if found is None:
            raise SystemExit(f"{argv[1]} is not a switch")
        node, leaf = found
        if leaf in node and isinstance(node[leaf], (dict, list)):
            raise SystemExit(f"{argv[1]} is a section")
        if leaf not in node:
            default = default_at(argv[1])
            if default is None or not isinstance(default, bool):
                raise SystemExit(f"{argv[1]} is not a switch")
            node[leaf] = default
        if not isinstance(node[leaf], bool):
            raise SystemExit(f"{argv[1]} is not a switch")
        node[leaf] = not node[leaf]
        save(path, config)
        print(f"{argv[1]} = {'on' if node[leaf] else 'off'}")
        return 0
    raise SystemExit(f"unknown command {command}")


if __name__ == "__main__":
    os.umask(0o077)
    raise SystemExit(main(sys.argv[1:]))

#!/usr/bin/env python3
"""Read and change the native quiet filters' settings.

The loader reloads quiet.json while Discord runs. These keys are launch-only:
fakenitro.streamQualityBypass, declutter.composerButtons, declutter.serverTags
(the row badge patch), declutter.serverBoost, and excludeH265. They take
effect on the next launch.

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
import tempfile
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
    },
    "notrack": {"disableAnalytics": True, "allowBadgeTracking": False},
    "clearUrls": True,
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
        "messageRequests": True,
    },
    "systemFont": True,
    # Deny H.265 receive so senders negotiate H.264. Read by the launcher;
    # the loader ignores it. Takes effect on the next launch.
    "excludeH265": False,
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


def read_json(path: Path) -> dict:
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


def owned_path(path: Path, kind) -> bool:
    info = path.lstat()
    return kind(info.st_mode) and info.st_uid == os.geteuid() and not info.st_mode & 0o022


def migrate_tags(data: Path) -> None:
    store = data / "store"
    if not store.is_dir() or not owned_path(store, stat.S_ISDIR):
        return
    import sqlite3

    for folder in store.iterdir():
        if not owned_path(folder, stat.S_ISDIR):
            continue
        path = folder / "cache.sqlite"
        marker = folder / ".server-tags-v3"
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
                        "OR instr(CAST(v AS TEXT), char(92) || 'u')) ORDER BY k LIMIT 8",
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
        with marker.open("x", encoding="ascii") as file:
            file.write("1\n")


def enable_performance(data: Path) -> None:
    path = data / "device_prefs.json"
    prefs = read_json(path)
    # Imported preferences and older backups may predate the 0600 default.
    for target in (path, path.with_suffix(".json.pre-performance")):
        try:
            mode = os.stat(target, follow_symlinks=False).st_mode & 0o777
            if mode != 0o600:
                os.chmod(target, 0o600, follow_symlinks=False)
        except (FileNotFoundError, NotImplementedError):
            pass
    field = "desktop.performance"
    backup = path.with_suffix(".json.pre-performance")
    desired = dict.fromkeys((
        "freeze_media", "plain_names", "flat_effects", "calm_loops", "small_caches", "no_prefetch",
    ), True)
    # Keep the six performance switches on. Other keys an update added stay
    # as they are. The first pass saves the untouched preferences once.
    if field in prefs:
        current = {}
        if isinstance(prefs.get(field), str):
            try:
                parsed = json.loads(prefs[field])
                if isinstance(parsed, dict):
                    current = parsed
            except (ValueError, RecursionError):
                pass
        merged = json.dumps({**current, **desired}, separators=(",", ":"))
        if prefs.get(field) != merged:
            if not backup.exists():
                save(backup, prefs)
            prefs[field] = merged
            save(path, prefs)
    elif not backup.exists():
        save(backup, prefs)
        prefs[field] = json.dumps(desired, separators=(",", ":"))
        save(path, prefs)


def prepare(data: Path, idle: bool) -> int:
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
    if (idle and data.is_dir() and owned_path(data.parent, stat.S_ISDIR)
            and owned_path(data, stat.S_ISDIR)):
        try:
            enable_performance(data)
        except (OSError, ValueError, RecursionError):
            pass
        try:
            if valid and server_tags(config):
                migrate_tags(data)
        except Exception:
            # Never print database errors: they can include values from a row.
            print("discord-phoenix: cache migration skipped or incomplete", file=sys.stderr)
    if config.get("excludeH265") is True:
        print("h265")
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
    if command == "_prepare" and len(argv) == 3 and Path(argv[1]).is_absolute():
        return prepare(Path(argv[1]), argv[2] == "0")
    if command in ("set", "toggle"):
        # Hold the same sibling lock as the in-app writer from read to replace.
        # The descriptor closes when this short-lived process exits.
        if path.parent.is_symlink():
            raise SystemExit("unsafe settings directory")
        path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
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

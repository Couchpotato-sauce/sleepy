#!/usr/bin/env python3
"""Read and change the native quiet filters' settings.

The loader reloads quiet.json while Discord runs. Keys marked as launch-only
take effect on the next launch.

    discord-phoenix-quiet list
    discord-phoenix-quiet get declutter.quests
    discord-phoenix-quiet set declutter.quests off
    discord-phoenix-quiet toggle silentTyping
    discord-phoenix-quiet set extras.silencedUsers "123456789012345678"
    discord-phoenix-quiet path
"""

import json
import os
import stat
import sys
import tempfile
from pathlib import Path

DEFAULTS = {
    "declutter": {
        "profileDecorations": True,
        "serverTags": True,
        "avatarDecorations": True,
        "nameplates": True,
        "profileEffects": True,
        "profileFrames": True,
        "clanTags": True,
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
    "experiments": False,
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
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    except FileNotFoundError:
        return json.loads(json.dumps(DEFAULTS))
    except OSError as error:
        raise SystemExit(f"{path}: {error}") from error
    with os.fdopen(fd, "r", encoding="utf-8") as file:
        info = os.fstat(file.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > 1 << 20:
            raise SystemExit(f"{path}: not a small regular file")
        try:
            return json.load(file)
        except json.JSONDecodeError as error:
            raise SystemExit(f"{path}: {error}") from error


def save(path: Path, config: dict) -> None:
    parent = path.parent
    if not parent.exists():
        parent.mkdir(parents=True, mode=0o700)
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


def walk(config: dict, dotted: str):
    node = config
    parts = dotted.split(".")
    for part in parts[:-1]:
        if part not in node:
            raise SystemExit(f"no setting named {dotted}")
        node = node[part]
        if not isinstance(node, dict):
            raise SystemExit(f"{dotted}: {part} is not a section")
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


def coerce(old, raw: str):
    if isinstance(old, bool):
        lowered = raw.lower()
        if lowered in ("on", "true", "yes", "1"):
            return True
        if lowered in ("off", "false", "no", "0"):
            return False
        raise SystemExit(f"expected on/off, got {raw!r}")
    if isinstance(old, (int, float)):
        try:
            return type(old)(raw)
        except ValueError:
            raise SystemExit(f"expected a number, got {raw!r}")
    return raw


def main(argv: list[str]) -> int:
    path = config_path()
    if not argv or argv[0] in ("help", "-h", "--help"):
        print(__doc__.strip())
        return 0
    command = argv[0]
    config = load(path)
    if command == "path":
        print(path)
        return 0
    if command == "list":
        print(json.dumps(config, indent=2))
        return 0
    if command == "get":
        if len(argv) != 2:
            raise SystemExit("usage: discord-phoenix-quiet get <key>")
        node, leaf = walk(config, argv[1])
        if leaf not in node:
            default = default_at(argv[1])
            if default is None or isinstance(default, dict):
                raise SystemExit(f"no setting named {argv[1]}")
            print(json.dumps(default) if isinstance(default, bool) else default)
            return 0
        print(json.dumps(node[leaf]) if isinstance(node[leaf], bool) else node[leaf])
        return 0
    if command == "set":
        if len(argv) != 3:
            raise SystemExit("usage: discord-phoenix-quiet set <key> <value>")
        node, leaf = walk(config, argv[1])
        if leaf not in node:
            default = default_at(argv[1])
            if default is None or isinstance(default, dict):
                raise SystemExit(f"no setting named {argv[1]}")
            node[leaf] = default
        node[leaf] = coerce(node[leaf], argv[2])
        save(path, config)
        value = json.dumps(node[leaf]) if isinstance(node[leaf], bool) else node[leaf]
        print(f"{argv[1]} = {value}")
        return 0
    if command == "toggle":
        if len(argv) != 2:
            raise SystemExit("usage: discord-phoenix-quiet toggle <key>")
        node, leaf = walk(config, argv[1])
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
    raise SystemExit(main(sys.argv[1:]))

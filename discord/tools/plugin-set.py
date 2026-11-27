#!/usr/bin/env python3
"""List the Equicord plugins in an Equibop backup by state.

Usage:
    plugin-set.py [backup.json] [--disabled] [--desktop]

The default prints the enabled set, which is what the Phoenix ports follow.
--disabled prints the plugins that must stay out. --desktop prints the local
desktop plugin files and their versions.
"""

import argparse
import json
import os
import re
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "backup",
        nargs="?",
        default=os.path.expanduser("~/Desktop/equicord-all-backup-2026-11-26.json"),
    )
    parser.add_argument("--disabled", action="store_true")
    parser.add_argument("--desktop", action="store_true")
    args = parser.parse_args()

    if args.desktop:
        root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        for rel in [
            "desktop/native/sleepy-quiet-src/src/filters",
            "desktop/layer-src/src",
        ]:
            path = os.path.join(root, rel)
            print(rel)
            if os.path.isdir(path):
                for name in sorted(os.listdir(path)):
                    if name.endswith(".rs"):
                        print(f"  {name}")
        settings = os.path.expanduser("~/.config/discord-phoenix/quiet.json")
        print(f"settings: {settings}")
        return 0

    with open(args.backup, encoding="utf-8") as handle:
        backup = json.load(handle)
    plugins = backup.get("settings", {}).get("plugins", {})
    if not plugins:
        print(f"{args.backup}: no settings.plugins", file=sys.stderr)
        return 1
    selected = {
        name
        for name, value in plugins.items()
        if bool(value.get("enabled")) != args.disabled
    }
    state = "disabled" if args.disabled else "enabled"
    print(f"{len(selected)} {state} plugins")
    for name in sorted(selected, key=str.lower):
        print(f"  {name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

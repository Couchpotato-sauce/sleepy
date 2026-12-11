#!/usr/bin/env python3
"""Build the Sleepy settings activity into the next free classesN.dex and add it to the manifest.

The activity is a plain Android Activity in the `:sleepy` process, so it does
not depend on Phoenix or on Discord's Application state. Compiling it here
keeps the decoded tree's smali free of hand-written classes.

Usage: settings.py <decompiled-base-dir>
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile

NAME = "dev.sleepy.discord.SleepySettingsActivity"
# No MAIN/LAUNCHER filter: the activity must not get its own app icon. Discord's
# Sleepy settings row starts it with an explicit same-app intent, which works
# with exported=false.
ACTIVITY = (
    '        <activity android:exported="false" android:label="Sleepy settings" '
    f'android:name="{NAME}" android:process=":sleepy" '
    'android:theme="@android:style/Theme.Material.NoActionBar"/>\n'
)


def tool(name: str) -> str:
    here = os.path.dirname(os.path.abspath(__file__))
    return os.path.join(here, "..", "tools", name)


def java() -> str:
    return os.path.join(tool("jre17"), "bin", "java")


def find_android_jar() -> str:
    """The newest platform android.jar under a known SDK root."""
    roots = [
        os.environ.get("ANDROID_SDK"),
        os.environ.get("ANDROID_HOME"),
        os.path.expanduser("~/portable-tools/android-sdk"),
        os.path.expanduser("~/Android/Sdk"),
    ]
    jars = []
    for root in filter(None, roots):
        platforms = os.path.join(root, "platforms")
        if not os.path.isdir(platforms):
            continue
        for name in os.listdir(platforms):
            jar = os.path.join(platforms, name, "android.jar")
            if os.path.exists(jar):
                jars.append(jar)
    def version(path: str) -> list[int]:
        name = os.path.basename(os.path.dirname(path))
        return [int(part) for part in re.findall(r"\d+", name)]

    return max(jars, default="", key=version)


def run(args: list[str], env: dict[str, str]) -> None:
    try:
        result = subprocess.run(
            args, env=env, text=True, capture_output=True, timeout=300
        )
    except subprocess.TimeoutExpired:
        raise SystemExit(f"[settings] {' '.join(args)} timed out")
    if result.returncode != 0:
        raise SystemExit(
            f"[settings] {' '.join(args)} failed:\n{result.stdout}{result.stderr}"
        )


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit("usage: settings.py <decompiled-base-dir>")
    base = os.path.abspath(sys.argv[1])
    source = os.path.join(
        os.path.dirname(os.path.abspath(__file__)),
        "settings",
        "SleepySettingsActivity.java",
    )
    android_jar = os.environ.get("ANDROID_JAR") or find_android_jar()
    if not android_jar or not os.path.exists(android_jar):
        raise SystemExit(
            "[settings] android.jar not found; set ANDROID_JAR or ANDROID_SDK"
        )
    if not os.path.exists(source):
        raise SystemExit(f"[settings] missing {source}")

    version_dir = os.path.dirname(os.path.dirname(base))
    # Pick the next free dex slot after the decoded tree's highest
    # smali_classesN.
    highest = 1
    for name in os.listdir(base):
        match = re.fullmatch(r"smali_classes(\d+)", name)
        if match:
            highest = max(highest, int(match.group(1)))
    dex_name = f"classes{highest + 1}.dex"
    out_dir = os.path.join(version_dir, "out")
    os.makedirs(out_dir, exist_ok=True)
    for stale in os.listdir(out_dir):
        if re.fullmatch(r"classes\d+\.dex", stale):
            os.remove(os.path.join(out_dir, stale))
    out = os.path.join(out_dir, dex_name)

    env = dict(os.environ)
    env["JAVA_HOME"] = os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "..", "tools", "jre17"
    )
    env["PATH"] = os.path.join(env["JAVA_HOME"], "bin") + os.pathsep + env.get("PATH", "")

    with tempfile.TemporaryDirectory(prefix="sleepy-settings-") as work:
        classes = os.path.join(work, "classes")
        os.makedirs(classes)
        run(
            [
                java(),
                "-cp",
                tool("ecj.jar"),
                "org.eclipse.jdt.internal.compiler.batch.Main",
                "-source",
                "8",
                "-target",
                "8",
                "-bootclasspath",
                android_jar,
                "-nowarn",
                "-d",
                classes,
                source,
            ],
            env,
        )
        dx = tool("dex2jar/dex-tools-v2.4/lib/dx-30.0.2.jar")
        run(
            [
                java(),
                "-cp",
                dx,
                "com.android.dx.command.Main",
                "--dex",
                f"--output={out}",
                classes,
            ],
            env,
        )

    # The previous tree may hold a hand-written copy of these classes. Removing
    # it keeps apktool from producing a second classes4.dex.
    stale = os.path.join(base, "smali_classes4", "dev", "sleepy")
    if os.path.isdir(stale):
        shutil.rmtree(stale)
    # Prune empty parents so apktool does not emit a second classes4.dex.
    for path in (
        os.path.join(base, "smali_classes4", "dev"),
        os.path.join(base, "smali_classes4"),
    ):
        if os.path.isdir(path) and not os.listdir(path):
            os.rmdir(path)

    manifest = os.path.join(base, "AndroidManifest.xml")
    with open(manifest, encoding="utf-8") as source:
        text = source.read()
    # Replace a declaration written by an older patch run instead of leaving it
    # in place; the launcher icon only disappears when the intent filter goes.
    pattern = re.compile(
        r'[ \t]*<activity [^>]*android:name="'
        + re.escape(NAME)
        + r'"[^>]*(?:/>|>.*?</activity>)\n',
        re.DOTALL,
    )
    text, replaced = pattern.subn("", text)
    if "</application>" not in text:
        raise SystemExit("[settings] no </application> in the manifest")
    text = text.replace("</application>", ACTIVITY + "    </application>", 1)
    fd, tmp = tempfile.mkstemp(prefix=".sleepy-", dir=os.path.dirname(manifest))
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as target:
            target.write(text)
        os.replace(tmp, manifest)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise
    if replaced:
        print("[settings] activity declaration replaced")
    else:
        print("[settings] activity added to the manifest")

    print(f"[settings] {dex_name} {os.path.getsize(out)} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

"""Exercise the launcher safety checks and warm-path behavior with a fake app tree."""

import os
import shutil
import subprocess
import tempfile
import time
import unittest
from pathlib import Path


HERE = Path(__file__).resolve().parents[1]
LAUNCHER_SRC = HERE / "arch" / "discord-phoenix.sh"
QUIETCTL = HERE / "native" / "quietctl.py"
ELF_HEADER = bytes.fromhex("7f454c4602010100000000000000000003003e00")


def write_loader(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(ELF_HEADER + b"\0" * 44)
    path.chmod(0o755)


def install_launcher(tmp: Path) -> Path:
    root = tmp / "root"
    bin_dir = root / "usr" / "bin"
    bin_dir.mkdir(parents=True)
    app = bin_dir / "discord-phoenix"
    app.write_text("#!/bin/sh\nexit 0\n")
    app.chmod(0o755)

    libdir = tmp / "lib"
    write_loader(libdir / "libphoenix.so")
    (libdir / "quiet-locators.json").write_text("{}\n")
    (libdir / "quiet-locators.json").chmod(0o644)

    helper_dir = tmp / "home" / ".local" / "bin"
    helper_dir.mkdir(parents=True)
    helper = helper_dir / "discord-phoenix-quiet"
    shutil.copy2(QUIETCTL, helper)
    helper.chmod(0o755)

    launcher = tmp / "launcher.sh"
    text = LAUNCHER_SRC.read_text()
    text = text.replace("__ROOT__", str(root))
    # Replace final execs with a visible marker so tests can inspect env.
    text = text.replace(
        '  exec "$root/usr/bin/discord-phoenix" --secrets file --in-window-popups "$@"\nfi\n'
        'exec "$root/usr/bin/discord-phoenix" --secrets file --in-window-popups "$@" >/dev/null 2>&1\n',
        '  printf \'LAUNCH\\n\'; env; exit 0\nfi\nprintf \'LAUNCH\\n\'; env; exit 0\n',
    )
    launcher.write_text(text)
    launcher.chmod(0o755)
    return launcher


class LauncherTest(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmpdir.cleanup)
        self.tmp = Path(self.tmpdir.name)
        self.home = self.tmp / "home"
        self.home.mkdir()
        self.xdg = self.home / ".local" / "share"
        self.launcher = install_launcher(self.tmp)

    def env(self, **extra):
        env = os.environ.copy()
        env["HOME"] = str(self.home)
        env.pop("XDG_DATA_HOME", None)
        env.pop("SLEEPY_LOG_PATH", None)
        env.pop("QUIET_STDERR", None)
        env.pop("SLEEPY_PHOENIX_ROOT", None)
        env["SLEEPY_PHOENIX_LIB"] = str(self.tmp / "lib")
        env.pop("LIBDISCORD_VIDEO_DENY_CODECS", None)
        env["QUIET_CONFIG"] = str(self.xdg / "discord-phoenix" / "quiet.json")
        env.update(extra)
        return env

    def run_launcher(self, *args, env=None, check=True):
        result = subprocess.run(
            ["/bin/sh", str(self.launcher), *args],
            capture_output=True, text=True,
            env=self.env() if env is None else env,
            timeout=10,
        )
        if check:
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        return result

    def test_warm_launch_reaches_exec_and_exports_env(self):
        result = self.run_launcher()
        self.assertIn("LAUNCH", result.stdout)
        self.assertIn(f"XDG_DATA_HOME={self.xdg}/discord-phoenix", result.stdout)
        self.assertIn(f"XDG_CACHE_HOME={self.xdg}/discord-phoenix/cache", result.stdout)
        self.assertIn("LD_PRELOAD=", result.stdout)
        self.assertIn("libphoenix.so", result.stdout)
        self.assertIn("MALLOC_ARENA_MAX=2", result.stdout)
        self.assertIn("SLEEPY_LOG_PATH=/dev/null", result.stdout)
        self.assertIn("DISCORD_DESKTOP_CRASH_REPORTS=0", result.stdout)

    def test_rejects_symlinked_loader(self):
        loader = self.tmp / "lib" / "libphoenix.so"
        real = self.tmp / "lib" / "real.so"
        loader.rename(real)
        loader.symlink_to(real)
        result = self.run_launcher(check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not an ELF loader", result.stderr)

    def test_rejects_group_writable_loader(self):
        loader = self.tmp / "lib" / "libphoenix.so"
        loader.chmod(0o775)
        result = self.run_launcher(check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not an ELF loader", result.stderr)

    def test_rejects_bad_loader_header(self):
        loader = self.tmp / "lib" / "libphoenix.so"
        loader.write_bytes(b"not-elf" + b"\0" * 60)
        result = self.run_launcher(check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not an ELF loader", result.stderr)

    def test_rejects_symlinked_data_dir(self):
        base = self.xdg / "discord-phoenix"
        base.parent.mkdir(parents=True, exist_ok=True)
        target = self.tmp / "outside"
        target.mkdir()
        base.symlink_to(target)
        result = self.run_launcher(check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("unsafe data directory", result.stderr)

    def test_rejects_group_writable_cache_dir(self):
        cache = self.xdg / "discord-phoenix" / "cache"
        cache.mkdir(parents=True)
        cache.chmod(0o770)
        result = self.run_launcher(check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("unsafe data directory", result.stderr)

    def test_rejects_nonabsolute_home(self):
        env = self.env(HOME="relative")
        result = subprocess.run(
            ["/bin/sh", str(self.launcher)], capture_output=True, text=True,
            env=env, timeout=10,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("HOME must be an absolute path", result.stderr)

    def test_seed_copy_is_atomic_and_skips_newer_cache(self):
        # First launch: seed copied into cache.
        seed_dst = self.xdg / "discord-phoenix" / "cache" / "discord-phoenix" / "quiet-locators.json"
        self.run_launcher()
        self.assertTrue(seed_dst.exists())
        first = seed_dst.read_text()

        # Make cache newer with different content; launcher must not overwrite it.
        seed_dst.write_text('{"newer":true}\n')
        os.utime(seed_dst, (seed_dst.stat().st_atime + 100, seed_dst.stat().st_mtime + 100))
        self.run_launcher()
        self.assertEqual(seed_dst.read_text(), '{"newer":true}\n')

        # Make source newer; launcher should copy it.
        src = self.tmp / "lib" / "quiet-locators.json"
        src.write_text('{"updated":true}\n')
        os.utime(src, (seed_dst.stat().st_atime + 200, seed_dst.stat().st_mtime + 200))
        self.run_launcher()
        self.assertEqual(seed_dst.read_text(), '{"updated":true}\n')
        self.assertEqual(seed_dst.stat().st_mode & 0o777, 0o600)

    def test_unsafe_helper_is_ignored(self):
        helper = self.home / ".local" / "bin" / "discord-phoenix-quiet"
        helper.chmod(0o775)  # group-writable
        result = self.run_launcher()
        # The helper is unsafe, but the launch must still proceed.
        self.assertIn("LAUNCH", result.stdout)

    def test_log_div_ids_marker(self):
        base = self.xdg / "discord-phoenix"
        base.mkdir(parents=True, exist_ok=True)
        marker = base / ".log-div-ids"
        marker.write_text("")
        result = self.run_launcher()
        self.assertIn("SLEEPY_LOG_UI=1", result.stdout)
        self.assertIn(f"SLEEPY_LOG_PATH={base}/div.log", result.stdout)
        self.assertFalse(marker.exists())

    def helper_wrapper(self):
        helper = self.home / ".local" / "bin" / "discord-phoenix-quiet"
        helper.write_text(
            "import os, runpy, sys\n"
            "with open(os.path.join(os.environ['HOME'], 'prepare-called'), 'a') as f:\n"
            "    f.write('1\\n')\n"
            f"runpy.run_path({str(QUIETCTL)!r}, run_name='__main__')\n"
        )
        helper.chmod(0o755)
        return helper

    def fake_pgrep(self, body):
        bin_dir = self.tmp / "fakebin"
        bin_dir.mkdir(exist_ok=True)
        pgrep = bin_dir / "pgrep"
        pgrep.write_text("#!/bin/sh\n" + body + "\n")
        pgrep.chmod(0o755)
        return bin_dir

    def env_with_pgrep(self, bin_dir, **extra):
        env = self.env(**extra)
        env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
        return env

    def test_idle_prepare_runs_once_then_uses_stamp(self):
        data = self.xdg / "discord-phoenix" / "discord-phoenix"
        data.mkdir(parents=True, mode=0o700)
        prefs = data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.helper_wrapper()
        env = self.env_with_pgrep(self.fake_pgrep("exit 1"))
        first = self.run_launcher(env=env)
        self.assertIn("LAUNCH", first.stdout)
        called = self.home / "prepare-called"
        self.assertTrue(called.exists())
        self.assertEqual(called.read_text().count("1"), 1)
        self.assertTrue((data / ".prepare-stamp").exists())
        second = self.run_launcher(env=env)
        self.assertIn("LAUNCH", second.stdout)
        self.assertEqual(called.read_text().count("1"), 1)

    def test_current_stamp_skips_the_client_scan(self):
        data = self.xdg / "discord-phoenix" / "discord-phoenix"
        data.mkdir(parents=True, mode=0o700)
        prefs = data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.helper_wrapper()
        marker = self.tmp / "pgrep-called"
        fakebin = self.fake_pgrep(f'echo called >> "{marker}"; exit 1')
        env = self.env_with_pgrep(fakebin)
        self.run_launcher(env=env)
        self.assertTrue(marker.exists())
        marker.unlink()
        self.run_launcher(env=env)
        self.assertFalse(marker.exists(), "the warm path ran pgrep")

    def test_changed_config_leaves_the_fast_path(self):
        data = self.xdg / "discord-phoenix" / "discord-phoenix"
        data.mkdir(parents=True, mode=0o700)
        prefs = data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.helper_wrapper()
        marker = self.tmp / "pgrep-called"
        fakebin = self.fake_pgrep(f'echo called >> "{marker}"; exit 1')
        env = self.env_with_pgrep(fakebin)
        self.run_launcher(env=env)
        marker.unlink()
        config = self.xdg / "discord-phoenix" / "quiet.json"
        config.write_text("{}\n")
        config.chmod(0o600)
        self.run_launcher(env=env)
        self.assertTrue(marker.exists(), "a changed config stayed on the fast path")

    def test_running_client_skips_prepare(self):
        data = self.xdg / "discord-phoenix" / "discord-phoenix"
        data.mkdir(parents=True, mode=0o700)
        prefs = data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.helper_wrapper()
        client_bin = self.tmp / "discord-phoenix"
        shutil.copy2("/bin/sleep", client_bin)
        client = subprocess.Popen([str(client_bin), "30"])
        def stop_client():
            client.terminate()
            client.wait(timeout=5)
        self.addCleanup(stop_client)
        for _ in range(100):
            if Path(f"/proc/{client.pid}/exe").exists():
                break
            time.sleep(0.01)
        fakebin = self.fake_pgrep('printf \'%s\\n\' "$FAKE_CLIENT_PID"')
        env = self.env_with_pgrep(fakebin, FAKE_CLIENT_PID=str(client.pid))
        result = self.run_launcher(env=env)
        self.assertIn("LAUNCH", result.stdout)
        self.assertFalse((self.home / "prepare-called").exists())


if __name__ == "__main__":
    unittest.main()

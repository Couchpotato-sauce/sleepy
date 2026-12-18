"""Exercise launcher maintenance with synthetic settings and cache data."""

import json
import os
import sqlite3
import stat
import subprocess
import sys
import tempfile
import unittest
from contextlib import closing
from pathlib import Path


CLI = Path(__file__).resolve().parents[1] / "native" / "quietctl.py"


class PrepareTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.data = Path(tmp.name) / "data"
        self.cache = self.data / "store" / "profile" / "cache.sqlite"
        self.cache.parent.mkdir(parents=True)
        self.marker = self.cache.with_name(".server-tags-v4")
        self.config = self.data / "quiet.json"
        with closing(sqlite3.connect(self.cache)) as conn, conn:
            conn.execute("CREATE TABLE users(k INTEGER PRIMARY KEY, v BLOB)")
            for key in range(20):
                row = json.dumps({"primary_guild": {"tag": "X"}, "content": "clan_tag"})
                conn.execute("INSERT INTO users VALUES(?, ?)", (key, row if key % 2 else row.encode()))

    def invoke(self, *args):
        return subprocess.run(
            [sys.executable, "-I", CLI, *args], capture_output=True, text=True,
            env={**os.environ, "QUIET_CONFIG": str(self.config)}, timeout=5,
        )

    def cli(self, *args):
        result = self.invoke(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.strip()

    def test_section_writes_are_rejected(self):
        self.config.write_text('{"fixEmbeds":{"enabled":true}}')
        result = self.invoke("set", "fixEmbeds", "off")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(json.loads(self.config.read_text()), {"fixEmbeds": {"enabled": True}})

    def test_sparse_file_reads_defaults_and_writes_sections(self):
        self.config.write_text("{}")
        self.assertEqual(self.cli("get", "hideCounts.friendRequests"), "true")
        self.cli("set", "hideCounts.friendRequests", "off")
        self.cli("toggle", "silentTyping")
        self.assertEqual(json.loads(self.config.read_text()), {
            "hideCounts": {"friendRequests": False}, "silentTyping": False,
        })
        self.assertEqual(self.config.with_name("quiet.json.lock").stat().st_mode & 0o777, 0o600)

    def test_malformed_settings_still_enable_performance(self):
        prefs = self.data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.config.write_text("not json")
        self.cli("_prepare", self.data, "0")
        performance = json.loads(json.loads(prefs.read_text())["desktop.performance"])
        self.assertFalse(performance["freeze_media"])
        self.assertTrue(performance["plain_names"])
        self.assertFalse(self.marker.exists())

    def test_stamp_records_a_complete_idle_prepare(self):
        self.config.write_text("{}")
        prefs = self.data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.cli("_prepare", self.data, "0", "stamp")
        stamp = self.data / ".prepare-stamp"
        self.assertTrue(stamp.exists())
        text = stamp.read_text()
        self.assertIn("version=1\n", text)
        self.assertIn("helper=", text)
        self.assertIn("config=", text)
        self.assertIn("prefs=", text)
        self.assertIn("profiles=1\n", text)
        self.assertIn(f"cache={self.cache.parent}\n", text)
        self.assertIn(f"marker={self.marker}\n", text)
        self.assertIn(f"marker={self.cache.with_name('.decorations-v3')}\n", text)
        self.assertIn(f"marker={self.data / '.cosmetics-media-v1'}\n", text)
        self.assertEqual(stamp.stat().st_mode & 0o777, 0o600)

    def test_stamp_sums_match_cksum(self):
        self.config.write_text("{}")
        prefs = self.data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.cli("_prepare", self.data, "0", "stamp")
        text = (self.data / ".prepare-stamp").read_text()

        def system_sum(data):
            return subprocess.run(
                ["cksum"], input=data, capture_output=True,
            ).stdout.decode().strip()

        self.assertIn(f"config={system_sum(self.config.read_bytes())}\n", text)
        self.assertIn(f"prefs={system_sum(prefs.read_bytes())}\n", text)
        self.assertIn(f"helper={system_sum(CLI.read_bytes())}\n", text)

    def test_malformed_config_writes_a_performance_only_stamp(self):
        self.config.write_text("not json")
        prefs = self.data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        self.cli("_prepare", self.data, "0", "stamp")
        stamp = self.data / ".prepare-stamp"
        self.assertTrue(stamp.exists())
        text = stamp.read_text()
        self.assertIn("mode=performance\n", text)
        self.assertNotIn("marker=", text)

    def test_equal_performance_content_is_not_rewritten(self):
        value = (
            '{"freeze_media":false,"no_prefetch":true,"small_caches":true,'
            '"calm_loops":true,"flat_effects":true,"plain_names":true}'
        )
        prefs = self.data / "device_prefs.json"
        prefs.write_text(json.dumps({"desktop.performance": value}))
        prefs.chmod(0o600)
        before = prefs.read_bytes()
        self.cli("_prepare", self.data, "0")
        self.assertEqual(prefs.read_bytes(), before)

    def test_symlinked_marker_prevents_stamp(self):
        self.config.write_text("{}")
        prefs = self.data / "device_prefs.json"
        prefs.write_text("{}")
        prefs.chmod(0o600)
        target = self.data / "outside"
        target.write_text("x")
        self.marker.symlink_to(target)
        self.cli("_prepare", self.data, "0", "stamp")
        self.assertFalse((self.data / ".prepare-stamp").exists())

    def test_list_does_not_advertise_the_dead_experiments_key(self):
        self.config.write_text("{}")
        listed = json.loads(self.cli("list"))
        self.assertNotIn("experiments", listed)
        self.assertIn("declutter", listed)

    def test_first_set_creates_the_settings_directory(self):
        self.config = self.data / "missing" / "quiet.json"
        self.cli("set", "silentTyping", "off")
        self.assertEqual(self.config.stat().st_mode & 0o777, 0o600)
        self.assertTrue(self.config.parent.is_dir())

    def test_removed_performance_stays_removed(self):
        prefs = self.data / "device_prefs.json"
        backup = prefs.with_suffix(".json.pre-performance")
        prefs.write_text("{}")
        prefs.chmod(0o600)
        backup.write_text("{}")
        backup.chmod(0o600)
        self.cli("_prepare", self.data, "0")
        self.assertNotIn("desktop.performance", json.loads(prefs.read_text()))

    def test_existing_performance_files_are_tightened(self):
        prefs = self.data / "device_prefs.json"
        prefs.write_text('{"desktop.performance":"{}"}')
        prefs.chmod(0o644)
        self.cli("_prepare", self.data, "0")
        self.assertEqual(prefs.stat().st_mode & 0o777, 0o600)

    def test_existing_performance_files_are_tightened_without_rewrite(self):
        prefs = self.data / "device_prefs.json"
        backup = prefs.with_suffix(".json.pre-performance")
        desired = dict.fromkeys((
            "plain_names", "flat_effects", "calm_loops", "small_caches",
            "no_prefetch",
        ), True)
        desired["freeze_media"] = False
        prefs.write_text(json.dumps({
            "desktop.performance": json.dumps(desired, separators=(",", ":")),
        }))
        backup.write_text("{}")
        prefs.chmod(0o644)
        backup.chmod(0o644)
        self.cli("_prepare", self.data, "0")
        self.assertEqual(prefs.stat().st_mode & 0o777, 0o600)
        self.assertEqual(backup.stat().st_mode & 0o777, 0o600)

    def test_enabled_migration_preserves_text_and_storage_types(self):
        self.config.write_text('{"declutter":{"clanTags":false,"serverTags":true}}')
        self.cli("_prepare", self.data, "0")
        self.assertEqual(self.marker.stat().st_mode & 0o777, 0o600)
        with closing(sqlite3.connect(self.cache)) as conn:
            rows = list(conn.execute("SELECT k, v FROM users ORDER BY k"))
        self.assertEqual(len(rows), 20)
        for key, value in rows:
            self.assertIsInstance(value, str if key % 2 else bytes)
            self.assertEqual(json.loads(value), {"primary_guild": None, "content": "clan_tag"})

    def test_decoration_migration_clears_cached_cosmetics(self):
        row = {
            "username": "u",
            "avatar_decoration_id": "a",
            "nameplate_id": "n",
            "profile_effect_id": "e",
            "profile_frame_sku_id": "f",
            "display_name_style": {"id": "s"},
            "banner": "h",
            "banner_color": "#000000",
            "content": "hello",
        }
        with closing(sqlite3.connect(self.cache)) as conn, conn:
            conn.execute("UPDATE users SET v=? WHERE k=0", (json.dumps(row).encode(),))
        self.config.write_text("{}")
        self.cli("_prepare", self.data, "0")
        marker = self.cache.with_name(".decorations-v3")
        self.assertEqual(marker.stat().st_mode & 0o777, 0o600)
        with closing(sqlite3.connect(self.cache)) as conn:
            value = conn.execute("SELECT v FROM users WHERE k=0").fetchone()[0]
        cleaned = json.loads(value)
        for key in (
            "avatar_decoration_id", "nameplate_id", "profile_effect_id",
            "profile_frame_sku_id", "display_name_style", "banner", "banner_color",
        ):
            self.assertNotIn(key, cleaned)
        self.assertEqual(cleaned["content"], "hello")

    def test_disabled_filters_clear_their_markers_for_a_later_enable(self):
        decorations = self.cache.with_name(".decorations-v3")
        media = self.data / ".cosmetics-media-v1"
        self.config.write_text("{}")
        self.cli("_prepare", self.data, "0")
        self.assertTrue(self.marker.exists())
        self.assertTrue(decorations.exists())
        self.assertTrue(media.exists())
        self.config.write_text(
            '{"declutter":{"serverTags":false,"profileDecorations":false}}'
        )
        self.cli("_prepare", self.data, "0")
        self.assertFalse(self.marker.exists())
        self.assertFalse(decorations.exists())
        self.assertFalse(media.exists())
        self.config.write_text("{}")
        self.cli("_prepare", self.data, "0")
        self.assertTrue(self.marker.exists())
        self.assertTrue(decorations.exists())
        self.assertTrue(media.exists())

    def test_cosmetic_media_purge_is_one_shot(self):
        media = self.data / "media" / "public" / "small"
        media.mkdir(parents=True)
        cached = media / (("a" * 64) + "-0-" + "-".join(["0" * 16] * 5))
        cached.write_bytes(b"cached image")
        refs = media / "public.refs"
        refs.write_text("a" * 64)
        self.config.write_text("{}")
        self.cli("_prepare", self.data, "0")
        marker = self.data / ".cosmetics-media-v1"
        self.assertEqual(marker.stat().st_mode & 0o777, 0o600)
        self.assertFalse(cached.exists())
        self.assertTrue(refs.exists())
        cached.write_bytes(b"new image")
        self.cli("_prepare", self.data, "0")
        self.assertTrue(cached.exists())

    def test_cosmetic_purge_does_not_follow_cache_parent_symlinks(self):
        self.config.write_text("{}")
        media = self.data / "media"
        outside = self.data.parent / "outside"
        for link, relative in ((media, "public/small"), (media / "public", "large")):
            with self.subTest(link=link.name):
                cached = outside / relative / "keep"
                cached.parent.mkdir(parents=True, exist_ok=True)
                cached.write_bytes(b"not in the cache")
                link.parent.mkdir(exist_ok=True)
                link.symlink_to(outside, target_is_directory=True)
                try:
                    self.cli("_prepare", self.data, "0")
                    self.assertTrue(cached.exists())
                    self.assertFalse((self.data / ".cosmetics-media-v1").exists())
                finally:
                    link.unlink()

    def test_legacy_off_and_busy_client_do_not_edit_a_cache(self):
        initial = self.cache.read_bytes()
        self.config.write_text('{"declutter":{"clanTags":false}}')
        self.assertEqual(self.cli("get", "declutter.serverTags"), "false")
        self.assertEqual(self.cli("_prepare", self.data, "0"), "")
        self.config.write_text('{"declutter":{"serverTags":true}}')
        self.cli("_prepare", self.data, "1")
        self.assertFalse(self.marker.exists())
        self.assertEqual(self.cache.read_bytes(), initial)

    def test_a_fifo_is_rejected_without_blocking(self):
        os.mkfifo(self.config)
        self.assertTrue(stat.S_ISFIFO(self.config.stat().st_mode))
        self.assertEqual(self.cli("_prepare", self.data, "0"), "")
        self.assertFalse(self.marker.exists())


if __name__ == "__main__":
    unittest.main()

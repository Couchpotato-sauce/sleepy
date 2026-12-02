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
        self.marker = self.cache.with_name(".server-tags-v3")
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
        self.assertTrue(performance["freeze_media"])
        self.assertTrue(performance["plain_names"])
        self.assertFalse(self.marker.exists())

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

    def test_legacy_off_and_busy_client_do_not_edit_a_cache(self):
        initial = self.cache.read_bytes()
        self.config.write_text('{"declutter":{"clanTags":false},"excludeH265":true}')
        self.assertEqual(self.cli("get", "declutter.serverTags"), "false")
        self.assertEqual(self.cli("_prepare", self.data, "0"), "h265")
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

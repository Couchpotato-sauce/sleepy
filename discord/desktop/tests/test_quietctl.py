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

    def cli(self, *args):
        return subprocess.run(
            [sys.executable, "-I", CLI, *args], check=True, capture_output=True, text=True,
            env={**os.environ, "QUIET_CONFIG": str(self.config)}, timeout=5,
        ).stdout.strip()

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

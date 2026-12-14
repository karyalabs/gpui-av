"""Run python3 -m unittest discover -s experiments/e20-memory."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from summary import summarize


class MemoryTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "runs.jsonl"
        sample = dict(rss_kib=4096, pss_kib=3072, private_kib=2048,
                      anonymous_pss_kib=1024, file_pss_kib=2048, shmem_pss_kib=None)
        self.rows = [dict(build=name, active_memory=sample, released_memory=sample,
                          dropped=1, rss_mib=3.75)
                     for name in ["before", "after", "after", "before"] * 2]

    def read(self):
        self.path.write_text("".join(json.dumps(row) + "\n" for row in self.rows))
        return list(summarize(self.path))

    def test_counter_units_and_aggregates(self):
        first, second = self.read()
        self.assertEqual(first["active_memory"]["rss_mib"], 4)
        self.assertEqual(first["active_memory"]["pss_mib"], 3)
        self.assertEqual(first["rss_mib"], 3.75)
        self.assertNotIn("shmem_pss_mib", second["released_memory"])
        self.assertEqual(second["dropped"], 4)

    def test_executable_sizes_are_constant_within_each_build(self):
        for i, row in enumerate(self.rows):
            row.update(binary_bytes=8000 if row["build"] == "before" else 7000,
                       executable_pss_kib=1024 + 128 * i)
        first, second = self.read()
        self.assertEqual(first["executable_pss_mib"], 1.44)
        self.assertEqual(second["binary_bytes"], 7000)
        self.rows[0]["binary_bytes"] = 7000
        with self.assertRaises(ValueError):
            self.read()

    def test_partial_executable_measurements_fail(self):
        self.rows[0].update(binary_bytes=7000, executable_pss_kib=1024)
        with self.assertRaises(ValueError):
            self.read()

    def test_rejects_missing_run(self):
        self.rows.pop()
        with self.assertRaises(ValueError):
            self.read()

    def test_rejects_inconsistent_counters(self):
        self.rows[2]["active_memory"]["pss_kib"] = 5000
        with self.assertRaises(ValueError):
            self.read()

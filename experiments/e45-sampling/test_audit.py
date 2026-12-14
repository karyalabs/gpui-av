import contextlib
import io
import json
import unittest

import audit


class PairTests(unittest.TestCase):
    def setUp(self):
        self.rows = [json.loads(line) for line in (audit.HERE / "initial.jsonl").read_text().splitlines()]
        self.index = {25 * n: n for n in range(400)}

    def matched(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return audit.audit(self.rows, self.index)

    def test_exclude_both_sides_and_keep_accounted_losses(self):
        pairs = self.matched()
        self.assertEqual(len(pairs), 3)
        self.assertEqual(sum(p["after"]["dropped"] for p in pairs), 3)
        self.assertIs(pairs[1]["before"], self.rows[3])
        self.rows[0]["presented"] -= 1
        self.assertEqual(len(self.matched()), 2)

    def test_bad_sound_and_incomplete_runs(self):
        self.rows[1]["matches"][0]["correlation"] = .1
        self.assertEqual(len(self.matched()), 2)
        self.rows.pop()
        with self.assertRaises(ValueError):
            self.matched()

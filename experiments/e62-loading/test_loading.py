import contextlib
import io
import unittest

from report import A, B, summarize


class InitializationTest(unittest.TestCase):
    def setUp(self):
        self.rows = [
            dict(mode="unused", policy=policy, registry_before=False, status=0,
                 registry_after=policy == A, loader=["loaded"] if policy == A else [],
                 metrics=dict(seconds=2.0, initial_mib=10, final_mib=12, cpu_ms=10))
            for policy in [A, B, B, A] * 2
        ]

    def test_balanced_trials(self):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            summarize(self.rows, "unused", {})
        self.assertEqual(len(out.getvalue().splitlines()), 2)

    def test_reject_accidental_preload_or_incomplete_scan(self):
        for index, change in [(1, dict(registry_after=True)), (1, dict(loader=["loaded"])),
                              (0, dict(registry_after=False)), (0, dict(loader=[]))]:
            with self.subTest(index=index, change=change), self.assertRaises(ValueError):
                rows = self.rows.copy()
                rows[index] = dict(rows[index], **change)
                summarize(rows, "unused", {})

    def test_reject_unbalanced_trials(self):
        with self.assertRaises(ValueError):
            summarize(self.rows[:-1], "unused", {})

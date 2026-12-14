import unittest
from unittest.mock import patch

import summary


class AuditTests(unittest.TestCase):
    def test_incomplete_backend(self):
        with self.assertRaisesRegex(ValueError, "order"):
            summary.validate([], False, None)

    def test_visible(self):
        order = summary.ORDER
        trials = [dict(label=label, stall_ms=stall, residual=0, span=240,
                       seek_picture_error_ms=[0]*20, seek_samples_ms=[10]*20)
                  for stall, labels in [(0, order), (800, order), (0, order[2:] + order[:2])]
                  for label in labels]
        with patch.dict(summary.audit, audit=lambda *_: dict(residual=0, span=240)):
            summary.validate(trials, True, None)
            trials[-1]["span"] -= 1
            with self.assertRaisesRegex(ValueError, "packet audit"):
                summary.validate(trials, True, None)
            trials[4]["stall_ms"] = 0
            with self.assertRaisesRegex(ValueError, "order"):
                summary.validate(trials, True, None)

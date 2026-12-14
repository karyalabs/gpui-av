import unittest

from compare import MODES, trials, verify
from summary import summarize


class OcclusionTests(unittest.TestCase):
    def test_counterbalance(self):
        order = list(trials())
        self.assertEqual(len(order), 24)
        for panel in MODES:
            self.assertEqual([build for _, mode, build in order if mode == panel],
                             ["stock", "painter", "painter", "stock"] * 2)
        for block in range(4):
            self.assertEqual({(p, b) for n, p, b in order if n == block},
                             {(p, b) for p in MODES for b in ("stock", "painter")})

    def test_reject_incomplete_series(self):
        with self.assertRaises(ValueError):
            summarize([], {})

    def test_preserve_losses_and_reject_bad_seeks(self):
        row = dict(backend="gstreamer", presenter="image", blank_bar=False,
                   first_picture_ms=400, media_seconds=10, unmounted=0,
                   start_picture_ns=3_000_000_000, end_picture_ns=13_000_000_000,
                   presented=239, dropped=1, seek_presented=20, seek_dropped=0,
                   seek_picture_error_ms=[0] * 20)
        index = {1800: 72, 7800: 312}
        self.assertEqual(verify(row, index), dict(span=240, residual=0))
        for change in (dict(seek_presented=19), dict(seek_dropped=1),
                       dict(seek_picture_error_ms=[None] * 20),
                       dict(seek_picture_error_ms=[50] * 20)):
            with self.subTest(change=change), self.assertRaises(ValueError):
                verify(row | change, index)

import unittest

from compare import audit


class AuditTest(unittest.TestCase):
    def check_window(self, **changes):
        row = dict(backend="gstreamer", presenter="image", blank_bar=False,
                   first_picture_ms=400, media_seconds=10, unmounted=0,
                   start_picture_ns=3_000_000_000, end_picture_ns=13_000_000_000,
                   presented=214, dropped=3)
        row.update(changes)
        return audit(row, {1800: 72, 7800: 312, 7825: 313})

    def test_signed_gap(self):
        self.assertEqual(self.check_window(), dict(span=240, residual=23))
        self.assertEqual(self.check_window(dropped=26)["residual"], 0)
        self.assertEqual(self.check_window(dropped=27)["residual"], -1)
        self.assertEqual(self.check_window(end_picture_ns=13_041_666_666)["span"], 241)

    def test_invalid_comparisons(self):
        for override in (dict(start_picture_ns=3_000_010_000), dict(unmounted=1),
                         dict(blank_bar=True), dict(media_seconds=9), dict(presenter="overlay"),
                         dict(start_picture_ns=13_000_000_000), dict(first_picture_ms=6000)):
            with self.subTest(override=override), self.assertRaises(ValueError):
                self.check_window(**override)

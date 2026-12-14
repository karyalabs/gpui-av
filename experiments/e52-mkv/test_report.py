import unittest

import report


class Delivery(unittest.TestCase):
    def setUp(self):
        self.packets = {3_000_000_000: 72, 13_000_000_000: 312}
        self.row = dict(player="before", backend="gstreamer", media_seconds=10, presenter="image",
                        blank_bar=False, presented=239, unmounted=0, dropped=1,
                        seek_picture_error_ms=[0]*20, seek_samples_ms=[50]*20,
                        start_picture_ns=3_000_000_000, end_picture_ns=13_000_000_000,
                        monitor=dict(stream="float32le 2ch 22050Hz"),
                        matches=[dict(second=t, correlation=1, offset_samples=0) for t in (4, 9)])

    def test_interval_accounting(self):
        report.check(self.row, self.packets, True)
        for field, value in dict(dropped=0, presented=240, matches=[], seek_samples_ms=[],
                                 blank_bar=True, unmounted=1, presenter="overlay").items():
            with self.subTest(field=field), self.assertRaises(ValueError):
                report.check({**self.row, field: value}, self.packets, True)

    def test_missing_timestamp(self):
        with self.assertRaises(KeyError):
            report.check(dict(self.row, end_picture_ns=13_001_000_000), self.packets, True)

    def test_backend(self):
        row = dict(self.row, audio=False, presented=0, unmounted=240, dropped=0)
        report.check(row, self.packets, False)
        with self.assertRaises(ValueError):
            report.check(dict(row, unmounted=0), self.packets, False)

import unittest

import report


class SoundTests(unittest.TestCase):
    def setUp(self):
        self.common = dict(media_seconds=10, start_picture_ns=3_000_000_000, monitor=dict(stream="float32le 2ch 22050Hz"),
                           matches=[dict(second=t, correlation=.98, offset_samples=50+t)
                                    for t in (4, 9)])
        self.reference = dict(self.common, player="mpv", audio=False, ao="pulse",
                              vo="x11", hwdec="no", window=[800, 530])
        self.stock = dict(self.common, player="gpui", backend="gstreamer", presenter="image",
                          blank_bar=False, unmounted=0, first_picture_ms=500,
                          end_picture_ns=13_000_000_000,
                          seek_picture_error_ms=[0]*20, seek_samples_ms=[10]*20,
                          presented=238, dropped=1)

    def test_preserves_unexplained_picture_interval(self):
        self.assertEqual(report.validate(self.stock, {1800: 0, 7800: 240}),
                         (5, dict(span=240, residual=1)))

    def test_reject_unmatched_routes(self):
        self.assertEqual(report.validate(self.reference, {}), (5, {}))
        for row in (dict(self.reference, ao="null"), dict(self.reference, window=[640, 360]),
                    dict(self.reference, start_picture_ns=3_083_333_333),
                    dict(self.stock, boundary={}), dict(self.stock, blank_bar=True), dict(self.stock, seek_samples_ms=[]),
                    dict(self.stock, start_picture_ns=1_600_000_000), dict(self.stock, matches=[])):
            with self.assertRaises(ValueError):
                report.validate(row, {1800: 0, 7800: 240})

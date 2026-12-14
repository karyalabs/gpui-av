import unittest

import report


class BoundaryTests(unittest.TestCase):
    def setUp(self):
        self.row = dict(backend="gstreamer", presenter="image", blank_bar=False,
                        start_clock_ns=3_180_000_000, end_clock_ns=13_180_000_000,
                        start_picture_ns=3_000_000_000, end_picture_ns=13_166_666_666,
                        media_seconds=10, unmounted=0, first_picture_ms=450,
                        presented=241, dropped=0, boundary=dict(
                            prior_picture_ns=3_000_000_000, prior_clock_ns=3_000_000_000,
                            submitted=0, reported_drops=3))
        self.index = {1800: 72, 7900: 316}

    def test_preserve_separate_drop_windows(self):
        result = report.stall(self.row, self.index)
        self.assertEqual(result["residual"], 3)
        self.assertEqual(result["pre_sample_drops"], 3)
        self.assertEqual(result["dropped"], 0)
        self.assertEqual(result["start_end_ms"][0], 180)
        with self.assertRaises(ValueError):
            report.playback([self.row], self.index)

    def test_reject_invalid_stall_or_clock(self):
        self.row["boundary"]["submitted"] = 1
        with self.assertRaises(ValueError):
            report.stall(self.row, self.index)
        self.row["end_clock_ns"] += 50_000_000
        with self.assertRaises(ValueError):
            report.boundaries(self.row)

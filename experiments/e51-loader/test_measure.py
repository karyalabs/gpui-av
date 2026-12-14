import unittest

import measure


class StartupTests(unittest.TestCase):
    def setUp(self):
        self.row = dict(backend="gstreamer", audio=True, presented=0, dropped=0,
                        unmounted=0, media_seconds=10, playing_ms=100,
                        startup=dict(created_us=10, play_returned_us=15, first_poll_us=30,
                                     max_poll_gap_us=21000, polls=6, observed_us=101000))

    def test_valid(self):
        measure.validate(self.row)

    def test_inconsistent_clock(self):
        for field, bad in dict(created_us=20, first_poll_us=1, polls=0,
                               observed_us=90000, max_poll_gap_us=101000).items():
            with self.subTest(field=field), self.assertRaises(ValueError):
                measure.validate(dict(self.row, startup={**self.row["startup"], field: bad}))

    def test_wrong_workload(self):
        for field, bad in dict(backend="other", presented=1, audio=False,
                               media_seconds=9, open_failure="StartupTimeout").items():
            with self.subTest(field=field), self.assertRaises(ValueError):
                measure.validate({**self.row, field: bad})

    def test_incomplete_pairs(self):
        with self.assertRaises(ValueError):
            measure.report([dict(self.row, build="before")])

import unittest

from analyze import active, groups, marker


class HandoffTest(unittest.TestCase):
    def test_boundaries_and_repeated_notifications(self):
        boundary = "gpui-av-gstreamer: 334 frames copied at 0.3 ms each"
        empty, events = groups([boundary, "E56 20 30 2 -1", boundary])
        self.assertEqual(empty, [])
        self.assertEqual(events, [(20, 30, 2, -1)])
        row = dict(start_picture_ns=10, end_picture_ns=40, frame_drops=dict(replaced=2))
        self.assertEqual(active(row, [(0, 10, 1, 1), (20, 30, 2, -1),
                                     (30, 40, 3, 0), (40, 50, 1, 0)]),
                         [(2, -1), (3, 0)])

    def test_zero_is_ambiguous(self):
        self.assertEqual([marker(t) for t in (-1, 0, 1)], ["absent", "zero", "positive"])

    def test_incomplete_trace(self):
        with self.assertRaises(ValueError):
            list(groups(["E56 20 30 5 4"]))
        row = dict(start_picture_ns=10, end_picture_ns=40, frame_drops=dict(replaced=1))
        with self.assertRaises(ValueError):
            active(row, [])
        with self.assertRaises(ValueError):
            active(row, [(20, 30, 5, 6)])

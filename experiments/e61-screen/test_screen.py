import unittest

import numpy as np

from check import match, thumbnail


class ScreenTest(unittest.TestCase):
    def setUp(self):
        self.ref = np.arange(128, dtype=np.float32).reshape(-1, 1, 1, 1)

    def test_matches_distinct_frames(self):
        rows = match(self.ref, self.ref[[60, 90, 120]])
        self.assertEqual([r["index"] for r in rows], [60, 90, 120])

    def test_rejects_blank_wrong_frozen_and_reversed(self):
        for values in ([0, 0, 0], [60, 90, 255], [60, 60, 60], [120, 90, 60]):
            with self.subTest(values=values), self.assertRaises(ValueError):
                match(self.ref, np.array(values).reshape(-1, 1, 1, 1))

    def test_controls_cannot_make_a_blank_picture_pass(self):
        frame = np.zeros((530, 800, 3), dtype=np.uint8)
        frame[450:] = 255
        self.assertFalse(thumbnail(frame.tobytes()).any())


if __name__ == "__main__":
    unittest.main()

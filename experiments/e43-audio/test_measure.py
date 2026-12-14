import unittest

import numpy as np

import measure


class AudioTests(unittest.TestCase):
    def setUp(self):
        self.sound = np.random.default_rng(42).normal(size=6*measure.RATE)

    def test_delay_and_gain(self):
        capture = np.pad(self.sound * 0.5, (321, 0))
        result = measure.match(self.sound, capture, 2)
        self.assertEqual(result["offset_samples"], 321)
        self.assertAlmostEqual(result["correlation"], 1)

    def test_silence_and_truncation(self):
        for data in (np.zeros_like(self.sound), self.sound[:measure.RATE], -self.sound):
            with self.assertRaises(ValueError):
                measure.match(self.sound, data, 2)

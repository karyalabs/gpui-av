import unittest

import numpy as np

from sync import within_budget
from verify import compare


class DecoderComparison(unittest.TestCase):
    def test_sync_check_rejects_missing_early_or_late_tones(self):
        def check(errors):
            return within_budget([{"audio": {"audio_minus_video_ms": errors}}], "audio", 1)

        self.assertTrue(check([-0.1, 0, 0.1]))
        self.assertFalse(check([0, 0]))
        self.assertFalse(check([-21, 0, 0]))
        self.assertFalse(check([0, 0, 21]))

    def test_identical_audio_is_finite(self):
        samples = np.ones((5, 2))
        result = compare([b"a"], [b"a"], samples, samples)
        self.assertEqual(result["rms_error"], 0.0)
        self.assertNotIn("signal_to_difference_db", result)

    def test_different_lengths_are_visible(self):
        samples = np.ones((5, 2))
        result = compare([b"a", b"b"], [b"a"], samples, samples[1:])
        self.assertEqual(result["frames"], [2, 1])
        self.assertEqual(result["identical_frames"], 1)
        self.assertEqual(result["samples_per_channel"], [5, 4])
        self.assertNotIn("rms_error", result)

    def test_detects_shift_despite_unequal_lengths(self):
        samples = np.random.default_rng(25).standard_normal((57 * 22050, 2))
        result = compare([], [], samples, samples[1024:])
        self.assertEqual(result["left_channel_offsets_samples"], [1024] * 4)
        self.assertEqual(result["aligned_rms_error"], 0)

    def test_order_matters(self):
        samples = np.ones((5, 2))
        result = compare([b"a", b"b"], [b"b", b"a"], samples, samples / 2)
        self.assertEqual(result["identical_frames"], 0)
        self.assertAlmostEqual(result["signal_to_difference_db"], 6.0206, places=4)

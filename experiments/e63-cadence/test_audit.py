import unittest

import audit


class AuditTest(unittest.TestCase):
    def setUp(self):
        self.index = {i * 25: i for i in range(1440)}
        self.metrics = dict(backend="avfoundation", presenter="surface", unmounted=0,
                            blank_bar=False, seconds=10, media_seconds=10,
                            presented=239, dropped=1, start_picture_ns=3_000_000_000,
                            end_picture_ns=13_000_000_000)
        self.record = dict(sample=audit.E35["SHA"], metrics=self.metrics)

    def check(self):
        return audit.audit(self.record, self.index)

    def test_reported_loss_is_accounted_for(self):
        row = self.check()
        self.assertEqual(row["dropped"], 1)
        self.assertEqual(row["issues"], [])

    def test_late_callback_does_not_imply_frame_loss(self):
        self.metrics.update(seconds=12, media_seconds=12, presented=288, dropped=0,
                            end_picture_ns=15_000_000_000,
                            timer=dict(background_ns=10**10, foreground_wait_ns=2*10**9,
                                       guard_requested=False))
        row = self.check()
        self.assertEqual(row["foreground_wait_ms"], 2000)
        self.assertEqual(row["issues"], ["duration"])
        self.assertEqual(row["residual"], 0)

    def test_unexplained_gaps_and_duplicates(self):
        for shown, residual in [(238, 1), (240, -1)]:
            self.metrics.update(presented=shown)
            row = self.check()
            self.assertEqual(row["residual"], residual)
            self.assertEqual(row["issues"], ["accounting"])

    def test_clock_mismatch_survives_balanced_counts(self):
        self.metrics.update(start_picture_ns=2_000_000_000, presented=263)
        self.assertEqual(self.check()["issues"], ["picture_span"])

    def test_checkpoint_does_not_count_as_complete(self):
        self.record["checkpoint"] = "paused"
        self.assertEqual(self.check()["issues"], ["incomplete"])

    def test_bad_endpoints_and_timer(self):
        for changes in [dict(start_picture_ns=None), dict(start_picture_ns=1_000_010_000),
                        dict(end_picture_ns=60_000_000_000), dict(presented=-1),
                        dict(timer=dict(background_ns=10**10, foreground_wait_ns=1_000_000,
                                        guard_requested=False))]:
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                audit.audit(dict(self.record, metrics=dict(self.metrics, **changes)), self.index)

    def test_background_snapshot_does_not_rescue_an_overrun(self):
        timer = dict(background_ns=10**10, foreground_wait_ns=10**9,
                     sample_ns=10**6, dispatch_ns=999_000_000, guard_requested=False,
                     cpu_percent=16.5, rss_mib=70.0,
                     rss_start_ns=10**10+500, rss_end_ns=10**10+2_000_500)
        self.metrics.update(seconds=11, timer=timer)
        row = self.check()
        self.assertEqual(row["issues"], ["duration"])
        self.assertEqual(row["dispatch_ms"], 999)
        self.assertEqual(row["wake_seconds"], 10)
        self.assertEqual(row["wake_cpu_percent"], 16.5)
        self.assertEqual(row["rss_read_ms"], 2)
        for key, value in [("rss_start_ns", 0), ("rss_end_ns", 1),
                           ("dispatch_ns", 10**9), ("sample_ns", -1),
                           ("cpu_percent", -1), ("rss_mib", 0)]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.metrics["timer"] = dict(timer, **{key: value})
                self.check()

    def test_wrong_sample(self):
        with self.assertRaises(ValueError):
            audit.audit(dict(self.record, sample="wrong"), self.index)

import unittest

import report


class Profiles(unittest.TestCase):
    def test_session_times_are_separate_from_active_counts(self):
        row = dict(presented=240)
        line = "gpui-av-gstreamer: 335 frames copied at 0.68 ms each; 330 drawn, 0.34 ms each in paint_image"
        report.profiles([row], line)
        self.assertEqual(row, dict(presented=240, copy_ms=.68, paint_ms=.34))
        for invalid in ("", line*2, line.replace("330", "239"), line.replace("335", "300")):
            with self.assertRaises(ValueError):
                report.profiles([row], invalid)

    def test_interim_cpu_and_delivery_are_separate(self):
        rows = [dict(cpu_percent=cpu, dropped=drops)
                for cpu, drops in [(29.9, 1), (30.69, 0), (30.99, 1), (31.0, 0)]]
        self.assertEqual(report.delivery(rows), (3, 1, 4))

    def test_incomplete_construction_series(self):
        with self.assertRaises(ValueError):
            report.construction([dict(width=640, height=360, frames=240, legacy=True)])

import unittest

import report


class ReuseTests(unittest.TestCase):
    def test_only_candidate_may_recycle(self):
        rows = [{"player": "before"}, {"player": "after"}]
        line = "gpui-av-gstreamer: 333 frames copied at 0.2 ms each; 330 drawn, 0.1 ms each in paint_image\n"
        marker = "gpui-av-gstreamer: 329 reuses\n"
        valid = line + marker + line
        self.assertEqual(report.counters(rows, valid), [(329, 333)])
        for invalid in (line*2, marker+line*2, line+marker*2+line, valid+line,
                        valid+marker, line+marker, valid.replace("329", "0"),
                        valid.replace("329", "333")):
            with self.assertRaises(ValueError):
                report.counters(rows, invalid)

    def test_reject_identical_but_empty_caption_references(self):
        rows = [dict(seconds=t, embedded="a"*64, sidecar="a"*64,
                     empty=("a" if t == 7 else "b")*64) for t in (4, 12, 7)]
        report.pictures(rows, rows)
        with self.assertRaises(ValueError):
            report.pictures(rows, rows[:-1])
        rows[0]["empty"] = rows[0]["embedded"]
        with self.assertRaises(ValueError):
            report.pictures(rows, rows)

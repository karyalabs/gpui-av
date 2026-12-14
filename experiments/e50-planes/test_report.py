import unittest

import report


class Formats(unittest.TestCase):
    def test_uses_actual_format_and_session_boundary(self):
        stock = report.PREFIX + report.STOCK + "\n"
        planar = report.PREFIX + report.PLANAR + "\n"
        end = "gpui-av-gstreamer: 332 frames copied at 0.11 ms each; 331 drawn, 0.2 ms each in paint_image\n"
        labels = ["before", "after"]
        valid = stock + end + planar + end
        report.routes(labels, valid)
        report.routes(labels, stock + valid)
        for bad in (valid.replace("format=I420", "format=BGRA"), valid + planar,
                    stock + planar + end + end, valid + end, stock + end,
                    planar + end + stock + end, stock + end + planar + stock + end):
            with self.assertRaises(ValueError):
                report.routes(labels, bad)

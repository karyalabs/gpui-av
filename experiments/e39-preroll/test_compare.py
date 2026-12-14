import unittest

from compare import counts, verify


class ResumeTests(unittest.TestCase):
    def test_reject_missing_or_multiple_diagnostics(self):
        text = ("negotiated appsink-bgra format=BGRA caps=memory:SystemMemory\n"
                "413 frames copied at 0.53 ms each; 412 drawn, 0.30 ms each in paint_image\n")
        self.assertEqual(list(counts(text)), [413, 412])
        for log in ("", text * 2, text.replace("BGRA", "I420")):
            with self.assertRaises(ValueError):
                counts(log)

    def test_require_every_post_resume_picture(self):
        resume = dict(start_ns=4_000_000_000, end_ns=4_166_666_666, presented=4,
                      first_ms=50, dropped=0)
        row = dict(backend="gstreamer", presenter="image", blank_bar=False, unmounted=0,
                   first_picture_ms=400, media_seconds=10, presented=240, dropped=0,
                   start_picture_ns=3_000_000_000, end_picture_ns=13_000_000_000,
                   copies=415, drawn=413, total_presented=413,
                   seek_picture_error_ms=[0] * 20, resumes=[resume] * 20)
        index = {1800: 72, 7800: 312, 2400: 96, 2500: 100}
        self.assertEqual(verify(row, index)["residual"], 0)
        for change, expected in ((dict(presented=3), 1), (dict(dropped=1), -1)):
            row["resumes"][0] = resume | change
            self.assertEqual(verify(row, index)["resume_residuals"][0], expected)
        for change in (dict(presented=5), dict(end_ns=4_166_680_000)):
            row["resumes"][0] = resume | change
            with self.assertRaises(ValueError):
                verify(row, index)

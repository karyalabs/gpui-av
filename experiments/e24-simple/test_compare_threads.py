"""Protect the E24 driver when E13 gains new command line options."""
import contextlib
import io
import json
import sys
import unittest
from unittest.mock import patch

import compare_threads


class DriverTests(unittest.TestCase):
    def test_driver_uses_visible_playback_without_display_counter(self):
        compare = compare_threads.compare
        out = io.StringIO()

        def check(args):
            self.assertTrue(args.threads and args.lifecycle and args.memory)
            self.assertFalse(args.unmounted or args.audio)
            self.assertIsNone(args.display)
            return dict(media_seconds=10, seek_picture_error_ms=[0])

        with patch.object(sys, "argv", ["compare_threads.py", "a", "b"]), \
                patch.object(compare, "mpv", side_effect=check), \
                patch.object(compare, "gpui", side_effect=check), \
                patch.object(compare, "DIGEST", compare.sha256(b"fixture").hexdigest()), \
                patch("pathlib.Path.read_bytes", return_value=b"fixture"), \
                contextlib.redirect_stdout(out):
            compare_threads.main()
        self.assertEqual([json.loads(line)["build"] for line in out.getvalue().splitlines()],
                         ["mpv", "stock", "patched", "patched", "stock", "mpv"] * 2)

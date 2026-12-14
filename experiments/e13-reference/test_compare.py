"""Run python3 -m unittest discover -s experiments/e13-reference."""
import io
import json
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import compare


class Transcript:
    def __init__(self, messages):
        self.requests = io.BytesIO()
        self.replies = iter(messages)

    def write(self, data):
        self.requests.write(data)

    def flush(self):
        pass

    def readline(self):
        return json.dumps(next(self.replies))


class ReferenceTests(unittest.TestCase):
    def test_rollup_counts_private_pages_and_preserves_missing_fields(self):
        raw = "Pss_File: 16 kB\nPrivate_Dirty: 12 kB\nPss: 28 kB\nRss: 44 kB\nPrivate_Clean: 4 kB"
        row = compare.rollup(raw)
        self.assertEqual(row["private_kib"], 16)
        self.assertEqual(row["pss_kib"], 28)
        self.assertEqual(row["file_pss_kib"], 16)
        self.assertIsNone(row["anonymous_pss_kib"])
        with self.assertRaises(KeyError):
            compare.rollup(raw.replace("12 kB", "12 MB"))

    def test_restart_is_counted_even_before_reply(self):
        stream = Transcript([
            {"event": "playback-restart"},
            {"request_id": 1, "error": "success", "data": 4},
        ])
        ipc = compare.Ipc(stream)
        self.assertEqual(ipc.get("time-pos"), 4)
        self.assertEqual(ipc.restarts, 1)
        request = json.loads(stream.requests.getvalue())
        self.assertEqual(request["command"], ["get_property", "time-pos"])

    def test_unavailable_property_is_not_zero(self):
        ipc = compare.Ipc(Transcript([{"request_id": 1, "error": "property unavailable"}]))
        with self.assertRaises(RuntimeError):
            ipc.get("frame-drop-count")

    @patch("compare.subprocess.check_output")
    def test_native_presenters_and_no_fallback(self, output):
        args = SimpleNamespace(audio=False, lifecycle=True, lab=Path("pacing"))
        for platform, name, presenter in [
            ("linux", "gstreamer", "image"),
            ("darwin", "avfoundation", "surface"),
            ("win32", "mediafoundation", "image"),
        ]:
            with self.subTest(platform=platform), patch.object(compare.sys, "platform", platform):
                row = {"backend": name, "presenter": presenter, "blank_bar": False}
                output.return_value = json.dumps(row)
                self.assertEqual(compare.gpui(args), row)
                for change in [{"backend": "fallback"}, {"presenter": "overlay"}, {"blank_bar": True}]:
                    output.return_value = json.dumps({**row, **change})
                    with self.assertRaises(RuntimeError):
                        compare.gpui(args)

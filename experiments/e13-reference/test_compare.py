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
        args = SimpleNamespace(audio=False, unmounted=False, lifecycle=True, lab=Path("pacing"))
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


class ThreadTests(unittest.TestCase):
    def test_stat_handles_nested_parentheses_and_ignores_children(self):
        rest = ["S"] + ["0"] * 19
        rest[11:15] = ["5", "3", "100", "100"]
        rest[19] = "500"
        key, value = compare.thread_cpu.parse_task("42 (x) (q) " + " ".join(rest))
        self.assertEqual(key, (42, 500))
        self.assertEqual(value, ("x) (q", 8))

    def test_profile_groups_ticks_and_skips_reused_ids(self):
        before = {(1, 2): ("app", 10), (3, 4): ("pool", 2),
                  (5, 6): ("pool", 7), (7, 8): ("temp", 12), (9, 10): ("A", 0)}
        after = {(1, 2): ("app", 26), (3, 4): ("pool", 10),
                 (5, 6): ("pool", 15), (7, 9): ("temp", 20), (9, 10): ("B", 4)}
        row = compare.thread_cpu.delta(before, after, 1, 8, 100)
        self.assertEqual(row["new"], 1)
        self.assertEqual(row["departed"], 1)
        self.assertEqual(row["percent"], {"[main]": 2., "pool": 2., "[renamed]": .5})

    def test_decreasing_counter_fails(self):
        with self.assertRaises(ValueError):
            compare.thread_cpu.delta({(1, 1): ("A", 3)}, {(1, 1): ("A", 2)}, 1, 8, 100)

    def test_display_counters_reject_reuse_and_restarts(self):
        start = ((42, 10), ("Xvfb", 50))
        for end in [((42, 11), ("Xvfb", 60)), ((42, 10), ("Xorg", 60)),
                    ((42, 10), ("Xvfb", 49))]:
            with self.assertRaises(ValueError):
                compare.thread_cpu.ticks_used(start, end)

    def test_display_uses_whole_process_over_matching_interval(self):
        server = ((42, 10), ("Xvfb", 100))
        app = ((1, 2), ("app", 10))
        # A disappearing worker is included only in the process totals.
        samples = [server, app, ((1, 2), ("app", 290)), ((42, 10), ("Xvfb", 132))]
        tasks = [{(1, 2): ("app", 10), (3, 4): ("worker", 1)}, {(1, 2): ("app", 50)}]
        with patch("thread_cpu.snapshot", side_effect=tasks), \
                patch("thread_cpu.process", side_effect=samples), \
                patch("thread_cpu.os.sysconf", return_value=100), \
                patch("thread_cpu.time.sleep"), \
                patch("thread_cpu.time.monotonic", side_effect=[1, 9, 9]):
            profile = compare.thread_cpu.sample(1, server)
        self.assertEqual(profile["departed"], 1)
        self.assertEqual(profile["percent"]["[main]"], 5)
        self.assertEqual(profile["display_sample"], {
            "server": "Xvfb", "seconds": 8, "player_percent": 35,
            "server_percent": 4, "combined_percent": 39,
        })

class BackendTests(unittest.TestCase):
    @patch("compare.sys.platform", "linux")
    @patch("compare.subprocess.check_output")
    def test_windowless_requires_active_video(self, output):
        args = SimpleNamespace(unmounted=True, audio=False, lifecycle=False, lab=Path("backend"))
        row = dict(backend="gstreamer", audio=False, presented=0, unmounted=240)
        output.return_value = json.dumps(row)
        self.assertEqual(compare.gpui(args), row)
        self.assertEqual(output.call_args.args[0], [args.lab.resolve(), compare.CLIP])
        for change in [dict(presented=1), dict(unmounted=0), dict(audio=True)]:
            output.return_value = json.dumps({**row, **change})
            with self.assertRaises(RuntimeError):
                compare.gpui(args)

    def test_null_output_requires_decoded_video_and_software_path(self):
        args = SimpleNamespace(unmounted=True, vo="null", hwdec="no")
        props = {"current-vo": "null", "hwdec-current": "no",
                 "video-params/w": 640, "video-params/h": 360}
        self.assertEqual(compare.video_output(props, args)["decoded_size"], [640, 360])
        for prop, value in [("video-params/w", None), ("video-params/h", 180),
                            ("hwdec-current", "vaapi"), ("current-vo", "x11")]:
            with self.assertRaises(RuntimeError):
                compare.video_output({**props, prop: value}, args)

    def test_visible_output_still_requires_matching_window(self):
        args = SimpleNamespace(unmounted=False, vo="x11", hwdec="no")
        props = {"current-vo": "x11", "hwdec-current": "no",
                 "osd-width": 800, "osd-height": 530}
        self.assertEqual(compare.video_output(props, args)["window"], [800, 530])
        with self.assertRaises(RuntimeError):
            compare.video_output({**props, "osd-height": 450}, args)

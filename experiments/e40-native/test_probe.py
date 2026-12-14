import argparse
import io
import json
from contextlib import redirect_stdout
from unittest import TestCase, mock

import probe


class ProbeTest(TestCase):
    def test_disconnect(self):
        stream = mock.Mock()
        stream.readline.return_value = b""
        with self.assertRaisesRegex(ConnectionError, "closed IPC"):
            probe.compare.Ipc(stream).get("time-pos")

    def run_probe(self, sample):
        output = io.StringIO()
        with mock.patch.object(probe.compare, "CLIP") as clip, \
             mock.patch.object(probe.compare, "DIGEST", probe.sha256(b"clip").hexdigest()), \
             mock.patch.object(probe.compare, "mpv", sample), redirect_stdout(output):
            clip.read_bytes.return_value = b"clip"
            failures = probe.probe(argparse.Namespace(examples=probe.Path(".")))
        return failures, [json.loads(line) for line in output.getvalue().splitlines()]

    def test_independent_failures(self):
        def mpv(args):
            if args.audio:
                raise RuntimeError("audio unavailable")
            return dict(media_seconds=10, cpu_percent=20, rss_mib=80)

        def gpui(args):
            return dict(media_seconds=10, cpu_percent=10, rss_mib=120, presented=0)

        def stalled(args, record):
            record["checkpoint"] = "paused"
            return gpui(args)

        with mock.patch.object(probe.compare, "gpui", gpui), mock.patch.object(probe, "video", stalled):
            failures, rows = self.run_probe(mpv)
        self.assertEqual(failures, [("audio", "mpv"), ("video", "gpui")])
        self.assertEqual(["error" in row for row in rows], [True, False, False, True])
        self.assertEqual(rows[-1]["metrics"]["presented"], 0)

    def test_lifecycle(self):
        args = argparse.Namespace(lab=probe.Path("pacing"), audio=False, unmounted=False)
        sample = dict(backend="mediafoundation", presenter="image", blank_bar=False, presented=240,
                      seek_failure={"target_seconds": 4})

        def checkpoint(phase):
            return (json.dumps(dict(checkpoint=phase, metrics=sample)) + "\n").encode()

        paused = checkpoint("active") + checkpoint("paused")
        complete = paused + checkpoint("seeked") + json.dumps(sample).encode() + b"\n"
        with mock.patch.object(probe.sys, "platform", "win32"), mock.patch.object(probe.subprocess, "run") as run:
            run.return_value = argparse.Namespace(returncode=0, stdout=complete)
            self.assertEqual(probe.video(args, {}), sample)
            for status, data, phase in [(0, paused + checkpoint("seek_timeout"), "seek_timeout"),
                                        (1, paused + b"{", "paused"), (1, complete, "seeked")]:
                run.return_value = argparse.Namespace(returncode=status, stdout=data)
                record = {}
                with self.assertRaises(RuntimeError):
                    probe.video(args, record)
                self.assertEqual(record, dict(checkpoint=phase, metrics=sample))
            run.side_effect = probe.subprocess.TimeoutExpired("lab", 45, output=paused)
            record = {}
            with self.assertRaisesRegex(RuntimeError, "timeout"):
                probe.video(args, record)
            self.assertEqual(record["checkpoint"], "paused")

    @mock.patch("probe.subprocess.check_output")
    def test_fallback_audio_route(self, output):
        args = argparse.Namespace(lab=probe.Path("backend"), audio=True, unmounted=False)
        row = dict(backend="gstreamer", audio=True, presented=0, unmounted=0)
        output.return_value = json.dumps(row)
        with mock.patch.object(probe.sys, "platform", "win32"):
            self.assertEqual(probe.fallback_audio(args), row)
            with self.assertRaises(RuntimeError):
                probe.compare.validate_gpui(row, args)
            for change in (dict(audio=False), dict(presented=1), dict(unmounted=1),
                           dict(backend="avfoundation"), dict(open_failure="OutputUnavailable")):
                output.return_value = json.dumps({**row, **change})
                with self.assertRaises(RuntimeError):
                    probe.fallback_audio(args)

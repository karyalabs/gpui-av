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

        with mock.patch.object(probe.compare, "gpui", gpui):
            failures, rows = self.run_probe(mpv)
        self.assertEqual(failures, [("audio", "mpv"), ("video", "gpui")])
        self.assertEqual(["error" in row for row in rows], [True, False, False, True])
        self.assertEqual(rows[-1]["metrics"]["presented"], 0)

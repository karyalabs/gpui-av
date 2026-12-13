"""Measure decoded flash/tone onset in GStreamer running time, before output."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

import numpy as np


def generate(path, rate, edit):
    # Single white frames and 50 ms tone bursts at seconds 1, 2 and 3.
    video = ("color=black:size=160x90:rate=24:duration=4,"
             "drawbox=color=white:t=fill:enable='eq(n,24)+eq(n,48)+eq(n,72)'")
    audio = ("aevalsrc=exprs='if(gte(t,1)*lt(mod(t,1),0.05),"
             f"0.6*sin(2*PI*1000*t),0)':s={rate}:d=4")
    subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", video,
                    "-f", "lavfi", "-i", audio, "-ac", "2", "-c:a", "aac",
                    "-c:v", "libx264", "-bf", "0", "-use_editlist", str(edit), path],
                   check=True)


def buffers(path, *stages):
    command = ["gst-launch-1.0", "-q", "filesrc", f"location={path}", "!", "qtdemux"]
    for stage in stages:
        command.extend(["!", stage])
    # Translate segment timestamps before logging. Use only the named
    # second identity's trace, since the first sees incoming timestamps.
    run = subprocess.run(command + ["!", "identity", "single-segment=true",
                                    "!", "identity", "name=probe", "silent=false",
                                    "!", "fdsink", "fd=1", "sync=false"],
                         env=dict(os.environ, GST_DEBUG="identity:7", GST_DEBUG_NO_COLOR="1"),
                         capture_output=True, check=True)
    offset = 0
    for size, pts in re.findall(rb"probe:sink\) \((\d+) bytes, .*?pts: 0:00:(\d+\.\d+),", run.stderr):
        end = offset + int(size)
        yield float(pts), run.stdout[offset:end]
        offset = end
    if not offset or offset != len(run.stdout):
        raise ValueError("identity timestamps do not cover all output bytes")


def flashes(path, decoder):
    events = []
    for pts, raw in buffers(path, "video/x-h264", "h264parse", decoder, "video/x-raw,format=I420"):
        if np.frombuffer(raw, np.uint8, count=160 * 90).mean() > 180:
            events.append(pts)
    return events


def tones(path, rate, decoder):
    events = []
    for pts, raw in buffers(path, "audio/mpeg", "aacparse", decoder, "audioconvert",
                            f"audio/x-raw,format=F32LE,layout=interleaved,channels=2,rate={rate}"):
        channel = np.frombuffer(raw, "<f4").reshape(-1, 2)[:, 0]
        above = np.flatnonzero(np.abs(channel) > 0.1)
        if above.size:
            onset = pts + int(above[0]) / rate
            if not events or onset - events[-1] > 0.5:
                events.append(onset)
    return events


def measure(path, rate, edit):
    generate(path, rate, edit)
    result = {"rate": rate, "edit_list": edit}
    for video, audio in [("avdec_h264", "avdec_aac"), ("openh264dec", "faad")]:
        picture = flashes(path, video)
        sound = tones(path, rate, audio)
        if len(picture) != 3 or len(sound) != 3:
            raise ValueError((picture, sound))
        result[audio] = {"flash_seconds": picture, "tone_seconds": sound,
                         "audio_minus_video_ms": [round((a - v) * 1000, 3)
                                                  for a, v in zip(sound, picture)]}
    return result


def within_budget(rows, decoder, tolerance_ms):
    return bool(rows) and all(
        len(row[decoder]["audio_minus_video_ms"]) == 3
        and all(abs(error) <= tolerance_ms for error in row[decoder]["audio_minus_video_ms"])
        for row in rows
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", choices=["avdec_aac", "faad"],
                        help="fail if a decoded onset differs from its flash by more than 1 ms")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        rows = [measure(Path(directory) / f"{rate}-{edit}.mp4", rate, edit)
                for rate in [22050, 48000] for edit in [1, 0]]
    print(json.dumps(rows, indent=2))
    if args.check and not within_budget(rows, args.check, 1):
        raise SystemExit(f"{args.check} exceeds the 1 ms fixture tolerance")

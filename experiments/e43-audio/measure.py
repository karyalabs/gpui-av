"""Compare playback processes feeding a private PulseAudio monitor on Linux."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from unittest.mock import patch

import numpy as np
import psutil

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "e13-reference"))
import compare

RATE = 48000


def stop(child):
    child.terminate()
    try:
        child.wait(timeout=3)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait()


@contextmanager
def server():
    with tempfile.TemporaryDirectory() as root:
        path = Path(root) / "native"
        cookie = Path(root) / "cookie"
        env = dict(PULSE_RUNTIME_PATH=root, PULSE_STATE_PATH=root, PULSE_COOKIE=str(cookie),
                   PULSE_SERVER=f"unix:{path}", PULSE_SINK="lab")
        with patch.dict(os.environ, env):
            command = ["pulseaudio", "-n", "--daemonize=no", "--exit-idle-time=-1",
                       "--use-pid-file=no", "--load=module-null-sink sink_name=lab rate=48000 channels=2",
                       f"--load=module-native-protocol-unix socket={path} auth-cookie={cookie}"]
            if os.environ.get("PA_MODULE_PATH"):
                command.append("--dl-search-path=" + os.environ["PA_MODULE_PATH"])
            child = subprocess.Popen(command)
            try:
                compare.wait_for(lambda: path.exists() or child.poll() is not None)
                if child.poll() is not None:
                    raise RuntimeError("private server failed")
                sinks = pactl("sinks")
                if len(sinks) != 1 or sinks[0]["name"] != "lab" or sinks[0]["driver"] != "module-null-sink.c":
                    raise RuntimeError("expected one private null sink")
                yield psutil.Process(child.pid)
            finally:
                stop(child)


def pactl(kind):
    return json.loads(subprocess.check_output(["pactl", "-f", "json", "list", kind], timeout=20))


def monitor(service, capture, snapshot=None):
    time.sleep(4)
    inputs = pactl("sink-inputs")
    if len(inputs) != 1 or inputs[0]["mute"] or inputs[0]["corked"]:
        raise RuntimeError("expected one active unmuted stream")
    player = psutil.Process(int(inputs[0]["properties"]["application.process.id"]))
    if player.ppid() != os.getpid():
        raise RuntimeError("unexpected audio client")
    procs = dict(player=player, service=service, capture=capture)
    first = snapshot(player.pid) if snapshot else None
    before = {name: compare.cpu(p) for name, p in procs.items()}
    start = time.monotonic()
    time.sleep(8)
    elapsed = time.monotonic() - start
    costs = {name: 100 * (compare.cpu(p) - before[name]) / elapsed for name, p in procs.items()}
    costs["player_and_service"] = costs["player"] + costs["service"]
    last = snapshot(player.pid) if snapshot else None
    result = dict(cpu=costs, service_mib=service.memory_info().rss / 1048576,
                  stream=inputs[0]["sample_specification"])
    if snapshot:
        result["snapshots"] = (first, last)
    return result


def mono(data):
    return np.frombuffer(data, "<i2").reshape(-1, 2).mean(axis=1)


def match(reference, capture, second):
    # Locate a one-second section in the monitor. Normalize by both
    # window energies, allowing for gain and different resamplers.
    target = reference[second*RATE:(second+1)*RATE]
    window = capture[(second-1)*RATE:(second+3)*RATE]
    if len(target) != RATE or len(window) != 4*RATE:
        raise ValueError("short monitor capture")
    size = 1 << (len(window)+RATE-1).bit_length()
    corr = np.fft.irfft(np.fft.rfft(window, size) * np.fft.rfft(target[::-1], size), size)
    energy = np.concatenate(([0.], np.cumsum(window**2)))
    scale = np.sqrt((energy[RATE:] - energy[:-RATE]) * np.sum(target**2))
    scores = corr[RATE-1:len(window)] / np.maximum(1, scale)
    best = int(np.argmax(scores))
    if scores[best] < .9:
        raise ValueError(f"weak match at {second}s: {scores[best]}")
    return dict(second=second, offset_samples=best-RATE, correlation=float(scores[best]))


def run(args, service, player, reference, *, snapshot=None):
    with tempfile.TemporaryFile() as pcm, ThreadPoolExecutor(1) as workers:
        capture = subprocess.Popen(["parec", "--device=lab.monitor", "--format=s16le",
                                    "--rate=48000", "--channels=2", "--latency-msec=50"], stdout=pcm)
        try:
            compare.wait_for(lambda: len(pactl("source-outputs")) == 1)
            sample = workers.submit(monitor, service, psutil.Process(capture.pid), snapshot)
            row = player(args)
            row["monitor"] = sample.result()
        finally:
            stop(capture)
        pcm.seek(0)
        audio = mono(pcm.read())
    row["matches"] = [match(reference, audio, second) for second in (4, 9)]
    if not 9.5 <= row["media_seconds"] <= 10.5 or row.get("unmounted", 0):
        raise ValueError("unexpected clock or unmounted pictures")
    if not args.audio and player is compare.gpui and not row.get("presented"):
        raise ValueError("missing video")
    if args.audio and row.get("presented", 0):
        raise ValueError("invalid audio-only playback")
    return row


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lab", type=Path)
    parser.add_argument("--video", action="store_true", help="use pacing with stock controls and mpv x11")
    parser.add_argument("--smoke", action="store_true")
    parser.add_argument("--candidate", type=Path, help="compare two lab binaries instead of mpv")
    args = parser.parse_args()
    if compare.sha256(compare.CLIP.read_bytes()).hexdigest() != compare.DIGEST:
        parser.error("wrong clip")
    if args.candidate and compare.sha256(args.lab.read_bytes()).digest() == compare.sha256(args.candidate.read_bytes()).digest():
        parser.error("identical binaries, rebuild the candidate")
    args.mpv, args.ao = "mpv", "pulse"
    args.threads = args.memory = False
    args.lifecycle = args.video
    args.unmounted = args.software_vulkan = False
    args.vo, args.hwdec = "x11", "no"
    args.audio_output = True
    args.audio = not args.video
    reference = mono(subprocess.check_output(["ffmpeg", "-v", "error", "-i", compare.CLIP,
                      "-vn", "-t", "12", "-ac", "2", "-ar", "48000", "-f", "s16le", "-"]))
    before = args.lab
    order = ["before", "after"] if args.candidate else ["mpv", "gpui"]
    with server() as service:
        for name in order if args.smoke else (order + order[::-1])*2:
            args.lab = args.candidate if name == "after" else before
            row = run(args, service, compare.mpv if name == "mpv" else compare.gpui, reference)
            print(json.dumps(dict(player=name, **row)), flush=True)

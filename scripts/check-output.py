"""Check Linux application audio through a private PulseAudio monitor."""
from array import array
from contextlib import contextmanager
import math
import os
from pathlib import Path
import subprocess
import tempfile
import time

RATE = 48000
SINK = "gpui_av_test"


@contextmanager
def running(args, env, **kwargs):
    process = subprocess.Popen(args, env=env, **kwargs)
    try:
        yield process
    finally:
        process.terminate()
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def check(phase, samples, reference):
    rms = math.sqrt(sum(x*x for x in samples) / len(samples))
    print(f"{phase}: RMS {rms:.1f}", flush=True)
    if phase in ("mute", "pause", "close"):
        if max(map(abs, samples)) > 4:
            raise RuntimeError(f"unexpected audio during {phase}")
        return
    # Adapted from Karya Labs’ E30 tone check (MIT, linked in desktop-release.md).
    # Each 250 ms window contains an integer number of both tone periods.
    def tone_power(hz):
        angle = math.tau * hz / RATE
        return sum(sum(x*f(angle*i) for i, x in enumerate(samples))**2
                   for f in (math.sin, math.cos)) * 2 / len(samples)**2

    voice, movie = tone_power(320), tone_power(640)
    if phase in ("both", "both_again"):
        # A dominant player must not mask a missing or attenuated peer.
        for power in (voice, movie):
            if not 0.85 * reference <= math.sqrt(power) <= 1.15 * reference:
                raise RuntimeError(f"incorrect concurrent levels during {phase}")
        power = voice + movie
    else:
        power = movie if phase in ("movie", "movie_only") else voice
    if rms < 100 or power < 0.9 * rms**2:
        raise RuntimeError(f"missing or unexpected tone during {phase}")
    if phase == "half" and not 0.45 < rms / reference < 0.55:
        raise RuntimeError("volume did not halve the signal")
    if phase in ("unmute", "resume", "voice_only", "movie_only") and not 0.95 < rms / reference < 1.05:
        raise RuntimeError(f"level did not recover after {phase}")
    return rms


def measure(root, env):
    binary = Path(os.getenv("CARGO_TARGET_DIR", "target")) / "debug/desktop-smoke"
    output = root / "monitor.raw"
    with output.open("wb") as stream, running([
        "parec", "--device=" + SINK + ".monitor", "--raw", "--format=s16ne",
        "--rate=" + str(RATE), "--channels=1", "--latency-msec=20",
    ], env, stdout=stream) as recorder:
        for _ in range(100):
            if recorder.poll() is not None:
                raise RuntimeError("monitor stopped")
            if output.stat().st_size > 0:
                break
            time.sleep(0.05)
        phases = ["voice", "half", "mute", "unmute", "pause", "resume", "movie",
                  "both", "voice_only", "both_again", "movie_only", "close"]
        reference = None
        with running(["timeout", "45", binary, "monitor", root / "voice.wav", root / "movie.mp4"],
                     env, stdout=subprocess.PIPE, text=True) as player, output.open("rb") as data:
            last = 0
            for phase in phases:
                marker = player.stdout.readline().strip()
                if marker != "sample " + phase:
                    raise RuntimeError(f"expected {phase}, received {marker!r}")
                end = data.seek(0, os.SEEK_END)
                size = RATE // 4 * 2
                if end - last < size:
                    raise RuntimeError("monitor did not supply fresh samples")
                data.seek(end - size)
                result = check(phase, array("h", data.read(size)), reference)
                if phase == "voice":
                    reference = result
                last = end
            if player.wait(timeout=5):
                raise RuntimeError("playback host failed")


def main(root):
    ff = ["ffmpeg", "-v", "error", "-nostdin"]
    subprocess.run(ff + ["-f", "lavfi", "-i", "sine=frequency=320:duration=20",
                         root / "voice.wav"], check=True)
    subprocess.run(ff + ["-i", "clips/real/Big Buck Bunny.mp4", "-f", "lavfi",
                         "-i", "sine=frequency=640:duration=20", "-t", "20",
                         "-map", "0:v:0", "-map", "1:a", "-c:v", "copy",
                         "-c:a", "aac", root / "movie.mp4"], check=True)
    subprocess.run(["gst-inspect-1.0", "pulsesink"], check=True, stdout=subprocess.DEVNULL)
    socket = root / "native"
    env = dict(os.environ, XDG_CONFIG_HOME=str(root), PULSE_RUNTIME_PATH=str(root), PULSE_STATE_PATH=str(root),
               GST_PLUGIN_FEATURE_RANK="pulsesink:1024,alsasink:0,pipewiresink:0,jackaudiosink:0,openalsink:0",
               PULSE_SERVER="unix:" + str(socket),
               PULSE_SINK=SINK)
    # No default startup script, hardware discovery or network listener.
    with running(["pulseaudio", "-n", "--exit-idle-time=-1", "--use-pid-file=no",
                  "-L", f"module-null-sink sink_name={SINK} rate={RATE}",
                  "-L", f"module-native-protocol-unix socket={socket}"], env) as server:
        for _ in range(100):
            if server.poll() is not None:
                raise RuntimeError("private PulseAudio daemon failed")
            if socket.exists():
                measure(root, env)
                return
            time.sleep(0.05)
        raise RuntimeError("private sound server did not start")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        main(Path(folder))

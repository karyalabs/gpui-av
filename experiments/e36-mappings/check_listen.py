"""Linux smoke check for display-free playback and termination."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import wave


def check(binary, args, expected):
    env = dict(os.environ)
    for name in ("DISPLAY", "WAYLAND_DISPLAY", "ZED_HEADLESS"):
        env.pop(name, None)
    start = time.monotonic()
    result = subprocess.run([binary, *args], env=env, timeout=12)
    if result.returncode != expected:
        raise RuntimeError(f"exit {result.returncode}, expected {expected}")
    return time.monotonic() - start


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "one second.wav"
        check(binary, [], 2)
        check(binary, [path], 1)
        with wave.open(str(path), "wb") as out:
            out.setparams((1, 2, 48000, 48000, "NONE", "NONE"))
            out.writeframes(bytes(96000))
        elapsed = check(binary, [path], 0)
        if elapsed < .9:
            raise RuntimeError("terminated before one second of audio could play")
        print(f"finished in {elapsed:.3f} s")

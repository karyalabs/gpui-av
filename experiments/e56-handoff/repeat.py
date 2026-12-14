"""Collect eight more unmodified playback windows with the timing build."""
import json
from pathlib import Path
import runpy
import subprocess
import sys
from types import SimpleNamespace

sys.path.insert(0, "experiments/e43-audio")
import measure


if __name__ == "__main__":
    packet = runpy.run_path("experiments/e35-accounting/compare.py")
    index = packet["timestamps"]()
    reference = measure.mono(subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", packet["CLIP"], "-vn", "-t", "12",
        "-ac", "2", "-ar", "48000", "-f", "s16le", "-"]))
    args = SimpleNamespace(lab=Path(sys.argv[1]), audio=False, audio_output=True,
                           unmounted=False, lifecycle=True, threads=False)
    with measure.server() as service:
        for _ in range(8):
            row = measure.run(args, service, measure.compare.gpui, reference)
            print(json.dumps(dict(case="repeat", **row)), flush=True)
            packet["audit"](row, index)

"""Compare retained handles after pause or close in a live Linux GPUI host."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

CLIP = Path("clips/real/Big Buck Bunny.mp4")
DIGEST = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--audio", action="store_true")
    args = parser.parse_args()
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != DIGEST:
        parser.error("run scripts/fetch-real-clips.sh --sample")
    for close in [False, True, True, False] * 2:
        cmd = [args.binary.resolve(), CLIP]
        if close:
            cmd.append("--close")
        if args.audio:
            cmd.append("--audio")
        row = json.loads(subprocess.check_output(
            cmd, timeout=65, env=dict(os.environ, GPUI_AV_MEMORY="1")))
        if row["close"] != close or row["audio"] != args.audio or not row["window"]["memory"]:
            raise RuntimeError("incorrect mode or unavailable Linux memory counters")
        for slot in ("first", "second"):
            run = row[slot]
            if run["backend"] != "gstreamer" or run["presenter"] != "image":
                raise RuntimeError(f"unexpected playback path: {run}")
            if abs(run["media_seconds"] - 10) > .5 or (run["presented"] == 0) != args.audio:
                raise RuntimeError(f"unexpected playback progress: {run}")
        print(json.dumps(row), flush=True)


if __name__ == "__main__":
    main()

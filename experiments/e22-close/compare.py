"""Run from the repository root. Pass directories containing reopen and residency."""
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
    parser.add_argument("stock", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("probe", choices=["reopen", "residency"])
    args = parser.parse_args()
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != DIGEST:
        parser.error("run scripts/fetch-real-clips.sh --sample")
    for audio in (False, True):
        for order, variant in enumerate(["stock", "candidate", "candidate", "stock"]):
            cmd = [getattr(args, variant).resolve() / args.probe, CLIP]
            reopen = args.probe == "reopen"
            if reopen:
                cmd.append("50")
            cmd.append("--close")
            if audio:
                cmd.append("--audio")
            output = subprocess.check_output(cmd, timeout=90, env=dict(os.environ, GPUI_AV_MEMORY="1"))
            rows = list(map(json.loads, output.splitlines()))
            if len(rows) != (50 if reopen else 1):
                raise RuntimeError("incomplete probe")
            for i, row in enumerate(rows, 1):
                if row["audio"] != audio:
                    raise RuntimeError("wrong media mode")
                if reopen:
                    if row["cycle"] != i or row["close_ms"] is None or not row["fds"]:
                        raise RuntimeError("invalid close sample")
                else:
                    if not row["close"] or not row["window"]["memory"]:
                        raise RuntimeError("expected close and Linux memory counters")
                    for slot in ("first", "second"):
                        run = row[slot]
                        if run["backend"] != "gstreamer" or run["presenter"] != "image":
                            raise RuntimeError("unexpected playback path")
                        if abs(run["media_seconds"] - 10) > .5 or (run["presented"] == 0) != audio:
                            raise RuntimeError("unexpected playback progress")
                print(json.dumps(dict(row, variant=variant, order=order)), flush=True)


if __name__ == "__main__":
    main()

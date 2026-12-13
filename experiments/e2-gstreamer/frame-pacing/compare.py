#!/usr/bin/env python3
"""Run two builds of the pacing example on one verified Big Buck Bunny clip."""

import argparse
import hashlib
import json
import statistics
import subprocess
from pathlib import Path

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA256 = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    args = parser.parse_args()
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA256:
        parser.error("Run scripts/fetch-real-clips.sh --sample to verify the clip")
    results = {"before": [], "after": []}
    # Alternate the starting build each pair to balance warm caches and load.
    for name in ["before", "after", "after", "before"] * 2:
        binary = getattr(args, name).resolve()
        raw = subprocess.check_output([binary, CLIP], timeout=45)
        run = json.loads(raw)
        if run["backend"] != "gstreamer" or abs(run["media_seconds"] - 10) > 0.5:
            raise RuntimeError(f"unexpected playback: {run}")
        results[name].append(run)
        print(json.dumps({"build": name, **run}), flush=True)
    for name, rows in results.items():
        medians = {
            field: statistics.median(row[field] for row in rows)
            for field in rows[0] if field != "backend"
        }
        print(json.dumps({"median": name, **medians}))


if __name__ == "__main__":
    main()

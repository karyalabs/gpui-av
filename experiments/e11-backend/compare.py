"""Compare two builds of the backend example, without a window or UI."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import statistics
import subprocess

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA256 = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--audio", action="store_true")
    args = parser.parse_args()
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA256:
        parser.error("Run scripts/fetch-real-clips.sh --sample")
    runs = {"before": [], "after": []}
    for build in ["before", "after", "after", "before"] * 2:
        command = [getattr(args, build).resolve(), CLIP]
        if args.audio:
            command.append("--audio")
        sample = subprocess.run(command, timeout=40, capture_output=True, text=True,
                                env=dict(os.environ, GPUI_AV_GSTREAMER_STATS="1"))
        if sample.returncode:
            raise RuntimeError(sample.stderr)
        row = json.loads(sample.stdout)
        stats = re.search(r"(\d+) frames copied at .*?; (\d+) drawn", sample.stderr)
        if (row["backend"] != "gstreamer" or abs(row["media_seconds"] - 10) > .5
                or row["audio"] != args.audio or not stats or int(stats[2]) != 0):
            raise RuntimeError(f"Invalid backend sample: {row}, {sample.stderr}")
        row["image_copies"] = int(stats[1])
        runs[build].append(row)
        print(json.dumps({"build": build, **row}), flush=True)
    for build, rows in runs.items():
        medians = {key: statistics.median(r[key] for r in rows)
                   for key, value in rows[0].items() if type(value) in (float, int)}
        print(json.dumps({"median": build, **medians}))


if __name__ == "__main__":
    main()

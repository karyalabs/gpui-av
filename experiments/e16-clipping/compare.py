"""Compare playback when the parent masks the entire player."""
import argparse
import filecmp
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
    args = parser.parse_args()
    if filecmp.cmp(args.before, args.after, shallow=False):
        parser.error("identical builds, use separate target directories")
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA256:
        parser.error("Run scripts/fetch-real-clips.sh --sample")
    samples = {"before": [], "after": []}
    for build in ["before", "after", "after", "before"] * 2:
        cmd = [getattr(args, build).resolve(), CLIP]
        if build == "after":
            cmd.append("--check")
        result = subprocess.run(cmd, env=dict(os.environ, GPUI_AV_GSTREAMER_STATS="1"),
                                capture_output=True, text=True, timeout=40)
        if result.returncode:
            raise RuntimeError(result.stderr)
        row = json.loads(result.stdout)
        stats = re.search(r"(\d+) frames copied at .*?; (\d+) drawn", result.stderr)
        if (row["backend"] != "gstreamer" or row["presenter"] != "image"
                or not stats or abs(row["media_seconds"] - 10) > .5):
            raise RuntimeError(f"unexpected playback: {row}")
        row.update(total_copies=int(stats[1]), total_draws=int(stats[2]))
        samples[build].append(row)
        print(json.dumps({"build": build, **row}), flush=True)
    for name, rows in samples.items():
        medians = {k: statistics.median(r[k] for r in rows)
                   for k, v in rows[0].items() if type(v) in (int, float)}
        print(json.dumps({"median": name, **medians}))


if __name__ == "__main__":
    main()

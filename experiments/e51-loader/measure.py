"""Measure the caller's wait separately from the first Playing event."""
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

CLIP = Path("clips/real/Big Buck Bunny.mp4")
DIGEST = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"
ORDER = ["before", "after", "after", "before"] * 2


def validate(row):
    if ("open_failure" in row or row.get("backend") != "gstreamer" or not row["audio"]
            or row["presented"] or row["unmounted"] or row["dropped"]
            or not 9.5 <= row["media_seconds"] <= 10.5):
        raise ValueError("unexpected route or clock")
    s = row["startup"]
    if not (all(type(s[k]) is int for k in ("created_us", "play_returned_us", "first_poll_us",
                                            "observed_us", "polls", "max_poll_gap_us"))
            and 0 <= s["created_us"] <= s["play_returned_us"] <= s["first_poll_us"]
            <= s["observed_us"] < 20_100_000 and s["polls"] > 0
            and 0 <= s["max_poll_gap_us"] <= s["observed_us"] - s["first_poll_us"]
            and 0 < row["playing_ms"] <= (s["observed_us"] + 1)/1000):
        raise ValueError("invalid startup timings")


def report(rows):
    if [r["build"] for r in rows] != ORDER:
        raise ValueError("wrong trial order")
    for row in rows:
        validate(row)
    for metric in ("created_us", "play_returned_us", "first_poll_us", "max_poll_gap_us",
                   "polls", "playing_ms", "cpu_percent", "rss_mib", "paused_cpu_percent",
                   "seek_ms", "after_drop_mib"):
        pairs = [{r["build"]: {**r, **r["startup"]}[metric] for r in rows[i:i+2]}
                 for i in range(0, len(rows), 2)]
        delta = [p["after"] - p["before"] for p in pairs]
        print(metric, *(round(median(p[b] for p in pairs), 3) for b in ORDER[:2]),
              "paired", round(median(delta), 3), "lower", sum(d < 0 for d in delta))


def run(before, after):
    if sha256(CLIP.read_bytes()).hexdigest() != DIGEST:
        raise ValueError("wrong sample")
    if sha256(before.read_bytes()).digest() == sha256(after.read_bytes()).digest():
        raise ValueError("identical builds")
    for label in ORDER:
        binary = before if label == "before" else after
        with tempfile.TemporaryDirectory() as temp:
            registry = Path(temp) / "registry.bin"
            env = dict(os.environ, GST_REGISTRY_1_0=str(registry), GST_REGISTRY=str(registry))
            raw = subprocess.check_output([binary.resolve(), CLIP, "--probe-audio"],
                                          env=env, timeout=85)
            row = dict(build=label, **json.loads(raw))
            if registry.stat().st_size == 0:
                raise ValueError("no registry generated")
            validate(row)
            print(json.dumps(row), flush=True)


if __name__ == "__main__":
    if len(sys.argv) == 3:
        run(*map(Path, sys.argv[1:]))
    else:
        path = Path(sys.argv[1]) if len(sys.argv) == 2 else Path(__file__).with_name("cold.jsonl")
        report([json.loads(line) for line in path.read_text().splitlines()])

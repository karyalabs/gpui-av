"""Report audio and full-player medians from an E26 result directory."""
import json
from pathlib import Path
from statistics import median
import sys


def read(path):
    with path.open() as stream:
        return [json.loads(line) for line in stream]


def compare(before, after, metrics):
    for metric in metrics:
        a, b = (median(r[metric] for r in rows) for rows in (before, after))
        print(f"  {metric:14} {a:8.3f} -> {b:8.3f}")


root = Path(sys.argv[1])
for filename in ("audio.jsonl", "long.jsonl"):
    rows = read(root / filename)
    if [r["build"] for r in rows] != ["before", "after", "after", "before"] * 2:
        sys.exit(f"{filename} requires four alternating pairs")
    for phase in ("visible", "clipped", "detached", "partial"):
        print(filename, phase)
        before = [r[phase] for r in rows if r["build"] == "before"]
        after = [r[phase] for r in rows if r["build"] == "after"]
        compare(before, after, ("renders", "cpu_percent", "rss_mib", "media_seconds", "dropped"))

before = read(root / "before-pacing.jsonl")
after = read(root / "after-pacing.jsonl")
for series in (before, after):
    if len(series) != 4 or not all(
        r["backend"] == "gstreamer" and r["presenter"] == "image"
        and not r["blank_bar"] and not r["unmounted"]
        and abs(r["seconds"] - 10) < 0.5
        and abs(r["media_seconds"] - r["seconds"]) < 0.5
        for r in series
    ):
        sys.exit("Expected four uninterrupted stock full-player video trials")
print("Full player")
compare(before, after, ("cpu_percent", "rss_mib", "video_fps", "max_drift_ms"))
for key in ("presented", "dropped"):
    print(f"  Total {key}: {sum(r[key] for r in before)} -> {sum(r[key] for r in after)}")

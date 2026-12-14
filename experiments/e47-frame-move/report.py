"""Check the E47 inputs before summarizing construction and playback separately."""
import json
from pathlib import Path
import re
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
audit = runpy.run_path(str(HERE.parent / "e45-sampling/audit.py"))
e44 = audit["e44"]
PROFILE = re.compile(r"gpui-av-gstreamer: (\d+) frames copied at ([\d.]+) ms each; (\d+) drawn, ([\d.]+) ms each in paint_image")


def read(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def construction(rows):
    sizes = [(640, 360, 240), (1920, 1080, 48), (3840, 2160, 12)]
    order = [True, False, False, True] * 2
    expected = [(w, h, frames, legacy) for w, h, frames in sizes for legacy in order]
    if [(r["width"], r["height"], r["frames"], r["legacy"]) for r in rows] != expected:
        raise ValueError("wrong construction order or sizes")
    for width, _, frames in sizes:
        for legacy in (True, False):
            group = [r for r in rows if r["legacy"] == legacy and r["width"] == width]
            print(width, "clone" if legacy else "move", "us/frame wall, CPU",
                  *(round(median(r[k]/frames/1000 for r in group), 2)
                    for k in ("elapsed_ns", "cpu_ns")))


def profiles(rows, log):
    matches = PROFILE.findall(log)
    if len(matches) != len(rows):
        raise ValueError("missing or extra GStreamer timing records")
    for row, (count, copy_ms, drawn, paint_ms) in zip(rows, matches):
        if not int(count) >= int(drawn) >= row["presented"] > 0:
            raise ValueError("incomplete image counters")
        row.update(copy_ms=float(copy_ms), paint_ms=float(paint_ms))


def timings(pairs):
    for field in ("copy_ms", "paint_ms"):
        print(field, *(median(p[label][field] for p in pairs) for label in ("before", "after")))


def delivery(rows):
    within = [r for r in rows if r["cpu_percent"] < 31]
    return len(within), sum(r["dropped"] == 0 for r in within), len(rows)


def playback(root, names):
    index = e44["video"]["timestamps"]()
    pooled = []
    for name in names:
        if name == "confirm":
            print("pooled first two")
            audit["summarize"](pooled)
            timings(pooled)
        print(name)
        rows = read(root / (name + ".jsonl"))
        profiles(rows, (root / (name + ".txt")).read_text())
        matched = audit["audit"](rows, index)
        for row in rows:
            counts = e44["video"]["audit"](row, index)
            print(row["player"], row["presented"], row["dropped"], counts)
        if matched:
            audit["summarize"](matched)
            timings(matched)
        pooled.extend(matched)
    print("pooled all")
    audit["summarize"](pooled)
    timings(pooled)
    for label in ("before", "after"):
        print(label, "under 31%, also zero drops, total", delivery([p[label] for p in pooled]))


if __name__ == "__main__":
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE
    construction(read(root / "construct.jsonl"))
    playback(root, ("paired", "repeat", "confirm"))

"""Summarize measured costs and thread names. Pass the directory holding both runs."""
from collections import Counter
import json
from pathlib import Path
from statistics import median
import sys


def groups(row):
    hits = Counter()
    for name, percent in row["thread_cpu"]["percent"].items():
        if name.startswith("llvmpipe-"):
            name = "llvmpipe"
        elif name.startswith("WSI "):
            name = "WSI"
        elif name.startswith("av:h264:"):
            name = "av:h264"
        elif name in ("qtdemux0:sink", "multiqueue0:src", "vqueue:src", "aqueue:src"):
            name = "GStreamer queues and demux"
        hits[name] += percent
    return hits


def report(title, rows):
    print(title, len(rows))
    for key in ("cpu_percent", "rss_mib", "max_drift_ms", "first_picture_ms", "seek_p95_ms",
                "paused_cpu_percent", "after_drop_mib"):
        if key in rows[0]:
            print(key, round(median(r[key] for r in rows), 3))
    for key in ("presented", "dropped", "frame-drop-count", "decoder-frame-drop-count"):
        if key in rows[0]:
            print(key, sum(r[key] for r in rows))
    if all("thread_cpu" in row for row in rows):
        samples = list(map(groups, rows))
        for key in sorted(set().union(*samples)):
            value = median(sample[key] for sample in samples)
            if value >= .1:
                print(key, round(value, 3))


def main(root):
    direct = [row for row in map(json.loads, (root / "paired.jsonl").read_text().splitlines())
              if "build" in row]
    repeat = list(map(json.loads, (root / "threads.jsonl").read_text().splitlines()))
    for name, label in (("before", "stock"), ("after", "patched")):
        a = [r for r in direct if r["build"] == name]
        b = [r for r in repeat if r["build"] == label]
        report("direct " + label, a)
        report("repeat " + label, b)
        report("pooled " + label, a + b)
    report("mpv", [r for r in repeat if r["build"] == "mpv"])
    pairs = []
    for rows, stock, patched in [(direct, "before", "after"), (repeat, "stock", "patched")]:
        runs = [r for r in rows if r["build"] in (stock, patched)]
        if len(runs) != 8:
            raise RuntimeError("expected four GPUI pairs per series")
        for x, y in zip(runs[::2], runs[1::2]):
            if x["build"] == y["build"]:
                raise RuntimeError("unpaired GPUI runs")
            pairs.append((x, y) if x["build"] == stock else (y, x))
    for key in ("cpu_percent", "rss_mib", "seek_p95_ms"):
        differences = [b[key] - a[key] for a, b in pairs]
        print(key, "median paired change", round(median(differences), 3),
              "lower in", sum(d < 0 for d in differences), "pairs")


if __name__ == "__main__":
    main(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent)

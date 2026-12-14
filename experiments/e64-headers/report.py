"""Report both E64 series with the same column order, including the reverse run."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent


def read(path):
    return list(map(json.loads, path.read_text().splitlines()))


def report(directory):
    labels = ["before", "after", "after", "before"] * 2
    probes = read(directory / "probe.jsonl")
    if len(probes) != 16 or len({r["info"] for r in probes}) != 1:
        raise ValueError("missing probes or inconsistent metadata")
    for name in ("original", "padded"):
        group = [row for row in probes if row["clip"] == name]
        if [row["version"] for row in group] != labels:
            raise ValueError("incomplete metadata series")
        for label in ("before", "after"):
            rows = [r for r in group if r["version"] == label]
            print(name, label, {k: median(r[k] for r in rows) for k in ("read", "ns", "peak_kib")})
    backend = {"before": [], "after": []}
    for filename in ("backend.jsonl", "backend-reversed.jsonl"):
        rows = [r for r in read(directory / filename) if "build" in r]
        if [r["build"] for r in rows] != labels:
            raise ValueError("incomplete backend series")
        for r in rows:
            if (r["backend"] != "gstreamer" or r["presented"] or r["audio"]
                    or abs(r["media_seconds"] - 10) > 0.5 or r["unmounted"] < 228):
                raise ValueError("unexpected windowless playback")
            label = r["build"]
            if filename == "backend-reversed.jsonl":
                label = "after" if label == "before" else "before"
            backend[label].append(r)
    for label, rows in backend.items():
        print("backend", label, "drops", sum(r["dropped"] for r in rows),
              {k: round(median(r[k] for r in rows), 3) for k in (
                  "cpu_percent", "rss_mib", "playing_ms", "seek_ms",
                  "paused_cpu_percent", "after_drop_mib")})
    runpy.run_path(str(HERE.parent / "e62-loading/warm.py"))["report"](directory, "whole moov / seek")


if __name__ == "__main__":
    report(Path(sys.argv[1]) if len(sys.argv) > 1 else HERE)

"""Separate the local buffered-range benchmark from boundary stall diagnostics."""
import json
from pathlib import Path
import runpy
import sys
from statistics import median

HERE = Path(__file__).resolve().parent
e45 = runpy.run_path(str(HERE.parent / "e45-sampling/audit.py"))
e44 = e45["e44"]


def boundaries(row):
    clocks = [row[side+"_clock_ns"] for side in ("start", "end")]
    if abs((clocks[1] - clocks[0]) / 1e9 - row["media_seconds"]) > 1e-6:
        raise ValueError("inconsistent clock readings")
    return [(clock - row[side+"_picture_ns"])/1e6
            for clock, side in zip(clocks, ("start", "end"))]


def stall(row, index):
    before = row["boundary"]
    if (before["submitted"] or before["prior_picture_ns"] != row["start_picture_ns"]
            or row["start_clock_ns"] - before["prior_clock_ns"] < 150_000_000):
        raise ValueError("foreground stall did not reproduce")
    counts = e44["video"]["audit"](row, index)
    return dict(**counts, pre_sample_drops=before["reported_drops"],
                start_end_ms=boundaries(row), presented=row["presented"], dropped=row["dropped"])


def playback(rows, index):
    if any("boundary" in r for r in rows):
        raise ValueError("stress diagnostic in playback series")
    pairs = e45["audit"](rows, index)
    e45["summarize"](pairs)
    for label in ("before", "after"):
        group = [r for r in rows if r["player"] == label]
        print(label, "start/end picture age ms", [[round(x, 2) for x in boundaries(r)] for r in group])
        print("max snapshot us", max(r[side+"_read_ns"] for r in group
                                      for side in ("start", "end"))/1000)
        probes = [r["buffer_probe"] for r in group]
        if not all(p["calls"] == 10_000 and p["elapsed_ns"] > 0 for p in probes):
            raise ValueError("invalid buffered probe")
        for field in ("elapsed_ns", "cpu_ns"):
            print(field, "per call", median(p[field]/p["calls"] for p in probes))


if __name__ == "__main__":
    directory = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE
    index = e44["video"]["timestamps"]()
    playback([json.loads(line) for line in (directory / "paired.jsonl").read_text().splitlines()], index)
    for line in (directory / "stall.jsonl").read_text().splitlines():
        print(stall(json.loads(line), index))

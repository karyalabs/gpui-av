"""Audit Matroska packet positions at the remuxed file's millisecond time base."""
import json
from pathlib import Path
import runpy
from statistics import median
import subprocess
import sys

from trials import HERE, ORDER, verify

soundtrack = runpy.run_path(str(HERE.parent / "e43-audio/summary.py"))["soundtrack"]


def index(path):
    verify(path)
    data = json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=time_base:packet=pts", "-of", "json", path,
    ]))
    pts = sorted(int(p["pts"]) for p in data["packets"])
    if data["streams"][0]["time_base"] != "1/1000" or len(set(pts)) != len(pts):
        raise ValueError("unexpected packet grid")
    return {ms * 1_000_000: i for i, ms in enumerate(pts)}


class IntervalMismatch(ValueError):
    """Keep both rows for inspection and exclude the entire pair."""


def check(row, packets, visible):
    if row["backend"] != "gstreamer" or not 9.5 <= row["media_seconds"] <= 10.5:
        raise ValueError("wrong clock or backend")
    if visible:
        if (row["presenter"] != "image" or row["blank_bar"] or row["unmounted"]
                or len(row["seek_picture_error_ms"]) != 20 or len(row["seek_samples_ms"]) != 20
                or not 3_000_000_000 <= row["start_picture_ns"] < 3_084_000_000):
            raise ValueError("unexpected scene or lifecycle")
        soundtrack(row)
        span = packets[row["end_picture_ns"]] - packets[row["start_picture_ns"]]
        if not 228 <= span <= 252:
            raise ValueError("unexpected timestamp span")
        residual = span - row["presented"] - row["dropped"]
        if residual:
            raise IntervalMismatch(f"{row['player']} residual {residual}")
    elif row["audio"] or row["presented"] or not 228 <= row["unmounted"] <= 252:
        raise ValueError("wrong windowless workload")


def report(path, packets, visible, repeat=None):
    rows = list(map(json.loads, path.read_text().splitlines()))
    if repeat:
        if len(rows) != len(ORDER):
            raise ValueError("incomplete initial series")
        rows.extend(map(json.loads, repeat.read_text().splitlines()))
    if [r["player"] for r in rows] != ORDER * (2 if repeat else 1):
        raise ValueError("incomplete trials")
    print(path.name if repeat is None else "pooled")
    matched = []
    for i in range(0, len(rows), 2):
        errors = []
        for row in rows[i:i+2]:
            try:
                check(row, packets, visible)
            except IntervalMismatch as error:
                errors.append(str(error))
        if errors:
            print("excluded pair", i//2 + 1, errors)
        else:
            matched.extend(rows[i:i+2])
    if not matched:
        raise ValueError("no matched pairs")
    rows = matched
    keys = ["cpu_percent", "rss_mib", "paused_cpu_percent", "after_drop_mib"]
    keys += ["first_picture_ms", "seek_p95_ms", "max_drift_ms"] if visible else ["playing_ms", "seek_ms"]
    for key in keys:
        pairs = [{r["player"]: r[key] for r in rows[i:i+2]} for i in range(0, len(rows), 2)]
        changes = [p["after"] - p["before"] for p in pairs]
        print(key, *(round(median(p[k] for p in pairs), 3) for k in ORDER[:2]),
              "paired", round(median(changes), 3), "lower", sum(x < 0 for x in changes))
    for name in ORDER[:2]:
        group = [r for r in rows if r["player"] == name]
        print(name, {k: sum(r[k] for r in group) for k in ("presented", "unmounted", "dropped")})
        if visible:
            print("max sample change", max(map(soundtrack, group)),
                  "inexact seeks", sum(e != 0 for r in group for e in r["seek_picture_error_ms"]))


if __name__ == "__main__":
    packets = index(Path(sys.argv[1]))
    folder = Path(sys.argv[2]) if len(sys.argv) == 3 else HERE
    report(folder / "backend.jsonl", packets, False)
    report(folder / "video.jsonl", packets, True)
    if (folder / "repeat.jsonl").exists():
        report(folder / "repeat.jsonl", packets, True)
        report(folder / "video.jsonl", packets, True, folder / "repeat.jsonl")

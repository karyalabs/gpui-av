"""Recheck E11 and E35 run order, packet accounting and paired changes."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
audit = runpy.run_path(str(HERE.parent / "e35-accounting/compare.py"))
ORDER = ["before", "after", "after", "before"]


def validate(rows, video, index):
    if not video:
        if [r["build"] for r in rows] != ORDER * 2:
            raise ValueError("backend trial order")
        for row in rows:
            if (row["backend"] != "gstreamer" or row["audio"] or row["image_copies"]
                    or row["presented"] or abs(row["media_seconds"] - 10) > .5
                    or row["unmounted"] <= 0):
                raise ValueError("unexpected windowless route")
        return
    expected = list(zip(ORDER * 2 + ORDER[2:] + ORDER[:2], [0]*4 + [800]*4 + [0]*4))
    if [(r["label"], r["stall_ms"]) for r in rows] != expected:
        raise ValueError("visible trial order")
    for row in rows:
        result = audit["audit"](row, index)
        if any(row[k] != v for k, v in result.items()):
            raise ValueError("packet audit mismatch")
        if len(row["seek_picture_error_ms"]) != 20 or len(row["seek_samples_ms"]) != 20:
            raise ValueError("incomplete seek test")


def summary(rows, video):
    key = "label" if video else "build"
    fields = ["cpu_percent", "rss_mib", "paused_cpu_percent", "after_drop_mib"]
    fields += (["first_picture_ms", "seek_p95_ms", "max_drift_ms"] if video
               else ["playing_ms", "seek_ms"])
    for field in fields:
        pairs = [dict((r[key], r[field]) for r in rows[i:i+2]) for i in range(0, len(rows), 2)]
        diff = [p["after"] - p["before"] for p in pairs]
        print(field, *(round(median(p[k] for p in pairs), 3) for k in ("before", "after")),
              "paired", round(median(diff), 3), "lower", sum(d < 0 for d in diff))
    for label in ("before", "after"):
        group = [r for r in rows if r[key] == label]
        totals = ["presented", "dropped", "unmounted"]
        if video:
            totals += ["span", "seek_presented", "seek_dropped"]
            print("residuals", [r["residual"] for r in group],
                  "inexact seeks", sum(e != 0 for r in group for e in r["seek_picture_error_ms"]))
        print(label, {k: sum(r[k] for r in group) for k in totals})



def load(directory, video, index):
    path = directory / ("player.jsonl" if video else "backend.jsonl")
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    rows = [r for r in rows if "median" not in r]
    validate(rows, video, index)
    return rows


if __name__ == "__main__":
    directories = [Path(d) for d in sys.argv[1:]] or [HERE, HERE / "repeat"]
    for video in (False, True):
        index = audit["timestamps"]() if video else None
        batches = [(d, load(d, video, index)) for d in directories]
        if len(batches) > 1:
            batches.append(("pooled", [r for _, batch in batches for r in batch]))
        for name, rows in batches:
            for stall in ([0, 800] if video else [0]):
                print(name, "player" if video else "backend", "stall ms", stall)
                summary([r for r in rows if r.get("stall_ms", 0) == stall], video)

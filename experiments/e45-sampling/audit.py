"""Keep every attempted pair visible, including exclusions and packet discrepancies."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
e44 = runpy.run_path(str(HERE.parent / "e44-sound/report.py"))


def audit(rows, index):
    if [r["player"] for r in rows] != e44["audio"]["TRIALS"]:
        raise ValueError("incomplete or reordered series")
    valid = []
    for i in range(0, len(rows), 2):
        pair = {row["player"]: row for row in rows[i:i+2]}
        reasons = []
        for label, row in pair.items():
            counts = e44["video"]["audit"](row, index)
            try:
                e44["validate"](row, index)
            except ValueError as e:
                reasons.append(f"{label} {e}")
            if counts["residual"]:
                reasons.append(f"{label} unexplained intervals {counts['residual']}")
        print("pair", i//2 + 1, reasons or "matched")
        if not reasons:
            valid.append(pair)
    return valid


def summarize(pairs):
    if not pairs:
        raise ValueError("no matched pairs")
    print(len(pairs), "matched pairs")
    for key in ("cpu_percent", "rss_mib", "first_picture_ms", "paused_cpu_percent",
                "seek_p95_ms", "max_drift_ms", "after_drop_mib"):
        changes = [p["after"][key] - p["before"][key] for p in pairs]
        print(key, *(round(median(p[label][key] for p in pairs), 3) for label in ("before", "after")),
              "paired change", round(median(changes), 3), "lower", sum(d < 0 for d in changes))
    for label in ("before", "after"):
        group = [p[label] for p in pairs]
        print(label, "submitted", sum(r["presented"] for r in group),
              "dropped", sum(r["dropped"] for r in group),
              "inexact seeks", sum(e != 0 for r in group for e in r["seek_picture_error_ms"]),
              "peak sample change", max(e44["audio"]["soundtrack"](r) for r in group))


if __name__ == "__main__":
    index = e44["video"]["timestamps"]()
    paths = list(map(Path, sys.argv[1:])) or [HERE / "initial.jsonl", HERE / "repeat.jsonl"]
    batches = []
    for path in paths:
        print(path.name)
        pairs = audit([json.loads(line) for line in path.read_text().splitlines()], index)
        summarize(pairs)
        batches.extend(pairs)
    if len(paths) > 1:
        print("pooled")
        summarize(batches)

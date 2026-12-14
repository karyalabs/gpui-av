"""Recheck and summarize an E35 series against the original clip."""
import json
from pathlib import Path
from statistics import median
import sys

from compare import audit, timestamps


def summary(rows):
    index = timestamps()
    for row in rows:
        if any(row[k] != v for k, v in audit(row, index).items()):
            raise ValueError("stored counts disagree with packet timestamps")
    if len(rows) != 12:
        raise ValueError("incomplete series")
    for stall in (0, 800):
        for label in ("before", "after"):
            group = [r for r in rows if r["stall_ms"] == stall and r["label"] == label]
            if len(group) != (2 if stall else 4):
                raise ValueError("unexpected group size")
            metrics = {key: round(median(row[key] for row in group), 2)
                       for key in ("cpu_percent", "rss_mib", "max_drift_ms",
                                   "first_picture_ms", "paused_cpu_percent",
                                   "seek_p95_ms", "after_drop_mib")}
            totals = {key: sum(row[key] for row in group)
                      for key in ("span", "presented", "dropped", "residual")}
            print(stall, label, metrics, totals)


if __name__ == "__main__":
    summary([json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()])

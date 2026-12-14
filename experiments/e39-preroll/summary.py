"""Audit the complete series and summarize frame and resume costs."""
import json
import math
from pathlib import Path
from collections import Counter
from statistics import mean, median
import sys

from compare import ORDER, audit, verify


def summary(rows, index):
    if tuple(r["build"] for r in rows) != ORDER:
        raise ValueError("missing or reordered trial")
    for row in rows:
        if any(row[k] != value for k, value in verify(row, index).items()):
            raise ValueError("stored packet audit mismatch")
    for label in ("before", "after"):
        group = [r for r in rows if r["build"] == label]
        resumes = [sample for r in group for sample in r["resumes"]]
        print(label)
        for field in ("copies", "drawn", "total_dropped", "span", "presented", "dropped"):
            print(field, sum(r[field] for r in group))
        print("extra copies", [r["copies"] - r["drawn"] for r in group])
        for field in ("cpu_percent", "rss_mib", "max_drift_ms", "first_picture_ms",
                      "paused_cpu_percent", "seek_p95_ms", "after_drop_mib"):
            print(field, round(median(r[field] for r in group), 3))
        print("max absolute residual", max(abs(r["residual"]) for r in group))
        differences = Counter(v for r in group for v in r["resume_residuals"])
        print("resume residuals", sorted(differences.items()))
        print("resume span", sum(v*n for v,n in differences.items())
              + sum(s["presented"] + s["dropped"] for s in resumes))
        for field in ("presented", "dropped"):
            print("resume", field, sum(s[field] for s in resumes))
        for field in ("cpu_ms", "first_ms"):
            values = sorted(s[field] for s in resumes)
            print(field, "median, mean, p95",
                  round(median(values), 2), round(mean(values), 2),
                  round(values[math.ceil(len(values)*.95) - 1], 2))


if __name__ == "__main__":
    summary([json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()],
            audit["timestamps"]())

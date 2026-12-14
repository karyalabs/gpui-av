"""Report per-layout medians and matched changes for a complete E38 run."""
import json
from pathlib import Path
from statistics import median
import sys

from compare import MODES, audit, trials, verify


def summarize(rows, index):
    keys = [(r["block"], r["panel"], r["build"]) for r in rows]
    if keys != list(trials()):
        raise ValueError("missing, duplicated or reordered run")
    for row in rows:
        for key, value in verify(row, index).items():
            if row[key] != value:
                raise ValueError("packet audit changed")
    groups = {}
    for panel in MODES:
        for renderer in ("stock", "painter"):
            group = [r for r in rows if (r["panel"], r["build"]) == (panel, renderer)]
            groups[panel, renderer] = group
            metrics = {key: round(median(r[key] for r in group), 2)
                       for key in ("cpu_percent", "rss_mib", "first_picture_ms",
                                   "max_drift_ms", "seek_p95_ms", "paused_cpu_percent",
                                   "after_drop_mib")}
            metrics["pss_mib"] = round(median(
                r["active_memory"]["pss_kib"] for r in group) / 1024, 2)
            totals = {key: sum(r[key] for r in group)
                      for key in ("span", "presented", "dropped", "seek_presented")}
            worst = max(group, key=lambda r: r["dropped"])
            print(panel, renderer, metrics, totals,
                  "worst drop count", worst["dropped"],
                  "largest clock offset", round(max(r["max_drift_ms"] for r in group), 2),
                  "max absolute residual", max(abs(r["residual"]) for r in group))

    def delta(a, b):
        print(a, "to", b)
        for key in ("cpu_percent", "rss_mib"):
            changes = [y[key] - x[key] for x, y in zip(groups[a], groups[b], strict=True)]
            print(key, round(median(changes), 2), "lower in", sum(v < 0 for v in changes))

    for panel in MODES:
        delta((panel, "stock"), (panel, "painter"))
    for renderer in ("stock", "painter"):
        delta(("covered", renderer), ("clipped", renderer))


if __name__ == "__main__":
    summarize([json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()],
              audit["timestamps"]())

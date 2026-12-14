"""Check output fingerprints and report process CPU time and resident memory."""
import json
from pathlib import Path
from statistics import median
import sys


def report(rows):
    labels = ["before", "after", "after", "before"] * 4
    if [(r["case"], r["label"]) for r in rows] != [
        (case, label) for case in ("bare", "signed") for label in labels
    ]:
        raise ValueError("incomplete or reordered comparison")
    for case in ("bare", "signed"):
        trials = [r for r in rows if r["case"] == case]
        if len({r["digest"] for r in trials}) != 1:
            raise ValueError("changed playlist or request URL")
        pairs = [{r["label"]: r for r in trials[i:i+2]} for i in range(0, len(trials), 2)]
        for key in ("cpu_ms", "rss_kib"):
            before, after = [[p[label][key] for p in pairs] for label in ("before", "after")]
            changes = [b-a for a, b in zip(before, after, strict=True)]
            print(case, key, "before, after, paired change",
                  *(round(median(x), 3) for x in (before, after, changes)),
                  "lower in", sum(x < 0 for x in changes))


if __name__ == "__main__":
    paths = list(map(Path, sys.argv[1:])) or [
        Path(__file__).with_name(f"{name}.jsonl")
        for name in ("shared-only", "results", "repeat")
    ]
    for path in paths:
        print(path.name)
        report(list(map(json.loads, path.read_text().splitlines())))

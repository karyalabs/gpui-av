"""Audit E57 against the packet, audio and stage counters before summarizing."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
paired = runpy.run_path(str(HERE.parent / "e45-sampling/audit.py"))
validate = runpy.run_path(str(HERE.parent / "e55-drops/diagnose.py"))["validate"]
GROUPS = ["foreground", "llvmpipe", "vqueue:src", "WSI swapchain q"]


def check_workers(pair):
    for row in pair.values():
        validate(row)
        stats = row["monitor"]["scheduler"]
        for name in GROUPS:
            count, cpu, wait, slices = stats[name]
            if count < 1 or min(cpu, wait, slices) < 0:
                raise ValueError("invalid scheduler counters")
    before, after = (pair[k]["monitor"]["scheduler"]["llvmpipe"][0]
                     for k in ("before", "after"))
    if before <= after:
        raise ValueError("no reduction in observed worker count")


def report(pairs):
    for pair in pairs:
        check_workers(pair)
    paired["summarize"](pairs)
    for label in ("before", "after"):
        rows = [p[label] for p in pairs]
        print(label, "CPU below 31%", sum(r["cpu_percent"] < 31 for r in rows),
              "with no drops", sum(r["cpu_percent"] < 31 and not r["dropped"] for r in rows))
        print("losses by stage", [sum(stage) for stage in zip(*map(validate, rows), strict=True)])
        for name in GROUPS:
            samples = [r["monitor"]["scheduler"][name] for r in rows]
            print(name, "threads, CPU ms, wait ms, timeslices",
                  *(round(median(field)/scale, 2) for field, scale in
                    zip(zip(*samples, strict=True), [1, 1e6, 1e6, 1], strict=True)))


if __name__ == "__main__":
    index = paired["e44"]["video"]["timestamps"]()
    pooled = []
    for path in list(map(Path, sys.argv[1:])) or [HERE / "initial.jsonl", HERE / "repeat.jsonl"]:
        print(path.name)
        pairs = paired["audit"](list(map(json.loads, path.read_text().splitlines())), index)
        report(pairs)
        pooled.extend(pairs)
    print("pooled")
    report(pooled)

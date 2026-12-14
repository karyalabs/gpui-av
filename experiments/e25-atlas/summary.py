"""Summarize E25 raw measurements in this directory or a supplied directory."""
import json
from pathlib import Path
from statistics import median
import sys

BUILDS = ("stock", "compact", "combined")


def by_build(rows):
    result = {}
    for name in BUILDS:
        group = sorted((r for r in rows if r["build"] == name), key=lambda r: r["trial"])
        if [r["trial"] for r in group] != list(range(4)):
            raise ValueError(f"expected four trials per build for {name}")
        result[name] = group
    return result


def panels(rows):
    for first in ("text", "icons"):
        groups = by_build([r for r in rows if r["first"] == first])
        for name, group in groups.items():
            def added(stage, start):
                return median(r[stage]["pss_kib"] - r[start]["pss_kib"] for r in group) / 1024

            print(first, name, "first, second, both, stress PSS increment (MiB)",
                  *(round(added(stage, start), 3) for stage, start in [
                      (first, "blank"), ("both", first), ("both", "blank"), ("stress", "blank")]))


def playback(rows):
    groups = by_build(rows)
    for name, group in groups.items():
        print(name)
        for key in ("cpu_percent", "rss_mib", "max_drift_ms", "first_picture_ms",
                    "paused_cpu_percent", "seek_p95_ms", "after_drop_mib"):
            print(key, round(median(r[key] for r in group), 3))
        for key in ("pss_kib", "shmem_pss_kib", "private_kib"):
            print(key, "in MiB", round(median(r["active_memory"][key] for r in group) / 1024, 3))
        print("frames, drops, worst seek error",
              sum(r["presented"] for r in group), sum(r["dropped"] for r in group),
              max(max(r["seek_picture_error_ms"]) for r in group))
        if name != "stock":
            for key in ("cpu_percent", "rss_mib"):
                change = [b[key] - a[key] for a, b in zip(groups["stock"], group)]
                print(key, "median paired change", round(median(change), 3),
                      "lower in", sum(x < 0 for x in change), "trials")


if __name__ == "__main__":
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent
    for report in (panels, playback):
        report(list(map(json.loads, (root / f"{report.__name__}.jsonl").read_text().splitlines())))

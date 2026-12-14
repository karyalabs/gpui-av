"""Read E23 JSON lines from stdin. Report medians and nearest-rank p95."""
import json
import math
from statistics import median
import sys


def summary(rows):
    for count in (6, 1):
        for variant in ("immediate", "batched"):
            runs = [r for r in rows if r["variant"] == variant and r["seek_count_per_update"] == count]
            if not runs:
                continue
            print(count, variant, len(runs))
            for key in ("seek_samples_ms", "seek_commands_ms", "seek_cpu_ms"):
                x = sorted(v for r in runs for v in r[key])
                print(key, round(median(x), 3), round(x[math.ceil(len(x) * .95) - 1], 3),
                      "mean", round(sum(x) / len(x), 3))
            for key in ("cpu_percent", "rss_mib", "paused_cpu_percent", "first_picture_ms",
                        "after_drop_mib"):
                print(key, round(median(r[key] for r in runs), 3))
            for key in ("presented", "dropped", "seek_presented", "seek_dropped"):
                print(key, sum(r[key] for r in runs))
            print("max picture error", max(max(r["seek_picture_error_ms"]) for r in runs))


if __name__ == "__main__":
    summary(list(map(json.loads, sys.stdin)))

"""Read E30 result lines from stdin."""
import json
import statistics
import sys
from collections import Counter

rows = [json.loads(line) for line in sys.stdin]
cases = Counter((r["build"], r["video"], r["first"], r["switch_ms"]) for r in rows)
if len(cases) != 16 or set(cases.values()) != {2}:
    sys.exit("Expected two paired trials in all eight scenarios")
for video in (False, True):
    for build in ("before", "after"):
        runs = [r for r in rows if r["video"] == video and r["build"] == build]
        print(build, "video" if video else "audio only")
        for key in ("cpu_percent", "peak_mib", "pcm_seconds", "elapsed"):
            print(key, round(statistics.median(r[key] for r in runs), 2))
        for key in ("unmounted", "dropped", "critical"):
            print(key, sum(r[key] for r in runs))
        print("all correct", sum(r["actual"] == r["expected"] for r in runs))
        print("correct windows", [sum(r["actual"][i] == r["expected"][i] for r in runs)
                                  for i in range(4)])

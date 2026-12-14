"""Summarize E29 JSON lines on stdin."""
import json
from statistics import median
import sys

rows = [json.loads(line) for line in sys.stdin]
if [row["build"] for row in rows] != ["before", "after", "after", "before"] * 2:
    sys.exit("Expected four alternating pairs")
for label in ("before", "after"):
    runs = [row for row in rows if row["build"] == label]
    print(label)
    for key in ("cpu_percent", "paused_cpu_percent", "rss_mib", "first_picture_ms",
                "seek_p95_ms", "max_drift_ms", "video_fps", "after_drop_mib"):
        print(key, round(median(r[key] for r in runs), 2))
    for key in ("presented", "dropped", "seek_presented", "seek_dropped"):
        print(key, sum(r[key] for r in runs))
    print("seek caption errors", sum(len(r["wrong"]) for r in runs))
    print("max seek picture offset ms", max(x for r in runs for x in r["seek_picture_error_ms"]))

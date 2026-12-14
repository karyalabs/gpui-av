"""Read E28 JSON lines from stdin. CPU uses one core as 100%."""
import json
from statistics import median
import sys

rows = [json.loads(line) for line in sys.stdin]
for mode in ("backend", "pacing"):
    trials = [row for row in rows if row["mode"] == mode]
    if [r["build"] for r in trials] != ["before", "after", "after", "before"] * 2:
        sys.exit(f"Incomplete series for {mode}")
    for build in ("before", "after"):
        runs = [row for row in trials if row["build"] == build]
        print(mode, build)
        for key in ("cpu_percent", "paused_cpu_percent", "paused_switches", "rss_mib",
                    "media_seconds", "playing_ms", "first_picture_ms", "seek_ms",
                    "seek_p95_ms", "max_drift_ms", "video_fps", "after_drop_mib"):
            if key in runs[0]:
                print(f"  {key} {median(r[key] for r in runs):.3f}")
        for key in ("presented", "dropped", "unmounted", "seek_presented", "seek_dropped"):
            if key in runs[0]:
                print(f"  total {key} {sum(r[key] for r in runs)}")
        if mode == "pacing":
            offsets = [x for r in runs for x in r["seek_picture_error_ms"]]
            print(f"  max seek picture offset ms {max(offsets):.3f}")

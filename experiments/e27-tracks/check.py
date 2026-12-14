"""Run one Linux test executable and report the whole test process cost."""
import json
import re
import resource
import subprocess
import sys
import time

binary, features = sys.argv[1:]
start = time.monotonic()
run = subprocess.run(
    [binary, "alternate_tracks_", "--ignored", "--test-threads=1", "--nocapture"],
    text=True, capture_output=True, timeout=60,
)
elapsed = time.monotonic() - start
usage = resource.getrusage(resource.RUSAGE_CHILDREN)
counts = re.findall(r"audio_only=(true|false) submitted=(\d+) unmounted=(\d+) dropped=(\d+)", run.stderr)
if (run.returncode or "2 passed" not in run.stdout or "CRITICAL" in run.stderr
        or [row[0] for row in counts] != ["false", "true"]):
    sys.exit(run.stdout + run.stderr)
print(json.dumps({
    "features": features,
    "seconds": elapsed,
    "cpu_percent": 100 * (usage.ru_utime + usage.ru_stime) / elapsed,
    "peak_rss_mib": usage.ru_maxrss / 1024,
    "sessions": [
        dict(audio_only=audio == "true", submitted=int(shown), unmounted=int(hidden), dropped=int(drops))
        for audio, shown, hidden, drops in counts
    ],
}))

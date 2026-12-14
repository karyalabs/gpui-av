"""Use the same local film, paired playback audit and two-second idle interval."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent


def report(directory):
    runpy.run_path(str(HERE.parent / "e62-loading/warm.py"))["report"](directory, "timer / bus")
    backend = [r for r in map(json.loads, (directory / "backend.jsonl").read_text().splitlines())
               if "build" in r]
    if [r["build"] for r in backend] != ["before", "after", "after", "before"] * 2:
        raise ValueError("unexpected trial order")
    if any(r["backend"] != "gstreamer" or r["audio"] or r["presented"]
           or abs(r["media_seconds"] - 10) > 0.5 or r["unmounted"] < 228 for r in backend):
        raise ValueError("invalid windowless trial")
    warm = list(map(json.loads, (directory / "warm.jsonl").read_text().splitlines()))
    reverse = list(map(json.loads, (directory / "reversed.jsonl").read_text().splitlines()))
    for label, other in (("before", "after"), ("after", "before")):
        rows = [r for r in backend if r["build"] == label]
        fields = ("paused_cpu_percent", "paused_switches", "cpu_percent", "rss_mib",
                  "playing_ms", "seek_ms", "after_drop_mib")
        print("backend", label, "drops", sum(r["dropped"] for r in rows),
              {k: round(median(r[k] for r in rows), 4) for k in fields})
        switches = [r["paused_switches"] for r in warm if r["player"] == label]
        switches.extend(r["paused_switches"] for r in reverse if r["player"] == other)
        print("full", label, "switches", switches, median(switches))


if __name__ == "__main__":
    report(Path(sys.argv[1]) if len(sys.argv) > 1 else HERE)

"""Summarize E22 JSON Lines alongside this script using nearest-rank p95."""
import json
from math import ceil
from pathlib import Path
from statistics import median


def report(probe):
    rows = [json.loads(line) for line in Path(__file__).with_name(probe + ".jsonl").read_text().splitlines()]
    for audio in [False, True]:
        for variant in ["stock", "candidate"]:
            group = [r for r in rows if r["audio"] == audio and r["variant"] == variant]
            if not group:
                continue
            print(probe, "audio" if audio else "video", variant, len(group))
            if probe == "reopen":
                samples = group
                timings = sorted(r["close_ms"] for r in group)
                print("close p50/p95/max", median(timings), timings[ceil(.95 * len(group)) - 1], max(timings))
                print("last RSS", [r["rss_mib"] for r in samples if r["cycle"] == 50])
                keys = ["cpu_ms", "open_to_100ms", "rss_mib"]
                idle = group
            else:
                samples = [r[slot] for r in group for slot in ("first", "second")]
                idle = [r["inactive"] for r in samples]
                print("submitted/dropped", sum(r["presented"] for r in samples),
                      sum(r["dropped"] for r in samples))
                print("second ready", median(r["second"]["ready_ms"] for r in group))
                print("closed RSS", median(r["rss_mib"] for r in idle))
                keys = ["command_ms", "ready_ms", "cpu_percent", "rss_mib", "drift_ms"]
            for key in keys:
                values = [r[key] for r in samples if r[key] is not None]
                if values:
                    print(key, "median/max", round(median(values), 3), round(max(values), 3))
            for key in ["threads", "fds"]:
                print(key, sorted(set(r[key] for r in idle)))


if __name__ == "__main__":
    report("reopen")
    report("residency")

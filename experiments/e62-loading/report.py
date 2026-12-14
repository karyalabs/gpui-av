"""Verify and summarize Linux fresh-registry trials."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
packet = runpy.run_path(str(HERE.parent / "e35-accounting/compare.py"))
A, B = "preload", "on-demand"


def summarize(rows, mode, index):
    if [r["policy"] for r in rows] != [A, B, B, A] * 2:
        raise ValueError("expected four balanced pairs")
    for record in rows:
        if record["mode"] != mode or record["status"] != 0 or record["registry_before"]:
            raise ValueError("wrong trial or nonempty registry")
        loaded = mode != "unused" or record["policy"] == A
        if record["registry_after"] != loaded or len(record["loader"]) != int(loaded):
            raise ValueError("unexpected registry or loader state")
        row = record["metrics"]
        if mode == "unused":
            if abs(row["seconds"] - 2) > 0.2:
                raise ValueError("wrong idle interval")
            row["growth_mib"] = row["final_mib"] - row["initial_mib"]
        elif mode == "audio":
            if (row["backend"] != "gstreamer" or not row["audio"]
                    or row["presented"] or row["unmounted"] or row["dropped"]
                    or abs(row["media_seconds"] - 10) > 0.5):
                raise ValueError("invalid audio playback")
        else:
            if packet["audit"](row, index)["residual"] or row["seek_picture_error_ms"] != [0] * 20:
                raise ValueError("video delivery or seeks did not reconcile")
    for policy in (A, B):
        selected = [r["metrics"] for r in rows if r["policy"] == policy]
        keys = ["cpu_ms", "growth_mib"] if mode == "unused" else [
            "cpu_percent", "rss_mib", "paused_cpu_percent", "after_drop_mib",
            *(["playing_ms", "seek_ms"] if mode == "audio" else
              ["first_picture_ms", "seek_p95_ms", "max_drift_ms"])]
        summary = {k: round(median(row[k] for row in selected), 3) for k in keys}
        if mode == "lifecycle":
            for k in ("presented", "dropped"):
                summary[k] = sum(row[k] for row in selected)
        print(mode, policy, summary)


if __name__ == "__main__":
    index = packet["timestamps"]()
    for mode in ("unused", "lifecycle", "audio"):
        file = Path(sys.argv[1]) / f"{mode}.jsonl"
        summarize(list(map(json.loads, file.read_text().splitlines())), mode, index)

"""Check the eight native Windows E62 trials before reporting medians."""
import json
from pathlib import Path
from statistics import median
import sys


def summarize(records):
    policies = ["preload", "on-demand", "on-demand", "preload"] * 2
    if [record["policy"] for record in records] != policies:
        raise ValueError("expected four balanced pairs")
    for record in records:
        loaded = record["policy"] == "preload"
        row = record["metrics"]
        if (record["status"] or record["mode"] != "lifecycle" or record["registry_before"]
                or record["registry_after"] != loaded or len(record["loader"]) != int(loaded)
                or any("available=true" not in line for line in record["loader"])):
            raise ValueError("unexpected registry or loader state")
        if (row["backend"] != "mediafoundation" or row["presenter"] != "image"
                or row["unmounted"] or row["blank_bar"]
                or abs(row["seconds"] - 10) > 0.5 or abs(row["media_seconds"] - 10) > 0.5
                or row["presented"] <= 0 or len(row["seek_picture_error_ms"]) != 20):
            raise ValueError("incomplete native run")
    for policy in policies[:2]:
        rows = [r["metrics"] for r in records if r["policy"] == policy]
        print(policy)
        for key in ("cpu_percent", "rss_mib", "first_picture_ms", "paused_cpu_percent",
                    "seek_p95_ms", "after_drop_mib"):
            print(key, round(median(row[key] for row in rows), 3))
        for key in ("presented", "dropped"):
            print(key, sum(row[key] for row in rows))
        print("exact seeks", sum(e == 0 for row in rows for e in row["seek_picture_error_ms"]))


if __name__ == "__main__":
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).with_suffix(".jsonl")
    summarize(list(map(json.loads, path.read_text().splitlines())))

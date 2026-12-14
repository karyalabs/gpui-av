"""Medians for E21. Compute memory increments within each process first."""
import argparse
import json
from pathlib import Path
from statistics import median

STAGES = ["app", "window", "registered", "first", "first_inactive",
          "second", "second_inactive", "drop_second", "drop_first"]


def stages(row):
    yield from (row[key] for key in STAGES[:3])
    for key in ("first", "second"):
        yield row[key]
        yield row[key]["inactive"]
    yield from (row[key] for key in STAGES[-2:])


def summarize(rows):
    if [r["close"] for r in rows] != [False, True, True, False] * 2:
        raise ValueError("expected four complete alternating pairs")
    if len({r["audio"] for r in rows}) != 1:
        raise ValueError("keep audio and video runs separate")
    for close in (False, True):
        group = [r for r in rows if r["close"] == close]
        points = [list(stages(r)) for r in group]
        out = {"audio": group[0]["audio"], "close": close}
        for i, stage in enumerate(STAGES):
            samples = [run[i] for run in points]
            values = {k: median(s[k] for s in samples) for k in ("fds", "threads")}
            for k in ("pss", "rss", "anonymous_pss", "file_pss", "shmem_pss"):
                if all(s["memory"].get(k + "_kib") is not None for s in samples):
                    values[k + "_mib"] = round(median(s["memory"][k + "_kib"] for s in samples) / 1024, 2)
            if i:
                values["delta_pss_mib"] = round(median(
                    run[i]["memory"]["pss_kib"] - run[i - 1]["memory"]["pss_kib"]
                    for run in points) / 1024, 2)
            if stage in ("first", "second"):
                for k in ("ready_ms", "cpu_percent", "drift_ms", "command_ms"):
                    if all(s[k] is not None for s in samples):
                        values[k] = round(median(s[k] for s in samples), 2)
                for k in ("presented", "dropped"):
                    values[k] = sum(s[k] for s in samples)
            out[stage] = values
        out["second_vs_first_pss_mib"] = round(median(
            r["second"]["memory"]["pss_kib"] - r["first"]["memory"]["pss_kib"]
            for r in group) / 1024, 2)
        yield out


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path, nargs="+")
    for path in parser.parse_args().series:
        with path.open() as stream:
            for report in summarize(list(map(json.loads, stream))):
                print(json.dumps(report))

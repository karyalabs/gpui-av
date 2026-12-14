"""Separate decoder and converter effects within each complete block."""
import json
from pathlib import Path
from statistics import median
import sys

from study import BLOCKS, MODES
import report


def compare(rows, packets, visible):
    if [r["player"] for r in rows] != sum(BLOCKS, []):
        raise ValueError("trial order or count")
    blocks = []
    for offset in range(0, len(rows), 4):
        group = rows[offset:offset+4]
        errors = []
        for row in group:
            try:
                report.check(row, packets, visible)
            except report.IntervalMismatch as error:
                errors.append(str(error))
        if errors:
            print("excluded block", offset//4 + 1, errors)
        else:
            blocks.append({r["player"]: r for r in group})
    if not blocks:
        raise ValueError("no complete blocks")
    print(len(blocks), "complete blocks", MODES)
    for metric in ["cpu_percent", "rss_mib", "after_drop_mib", "paused_cpu_percent"] + (
            ["first_picture_ms", "seek_p95_ms", "max_drift_ms"] if visible else ["playing_ms", "seek_ms"]):
        values = [median(b[mode][metric] for b in blocks) for mode in MODES]
        print(metric, *(round(v, 3) for v in values))
        if metric in ("cpu_percent", "rss_mib"):
            for mode in MODES[1:]:
                diff = [b[mode][metric] - b["auto"][metric] for b in blocks]
                print(mode, "median delta vs auto", round(median(diff), 3), "lower", sum(d < 0 for d in diff))
    for mode in MODES:
        group = [b[mode] for b in blocks]
        print(mode, {k: sum(r[k] for r in group) for k in ("presented", "unmounted", "dropped")})
        if visible:
            print("max sample change", max(map(report.soundtrack, group)),
                  "inexact seeks", sum(e != 0 for r in group for e in r["seek_picture_error_ms"]))
    return blocks


if __name__ == "__main__":
    folder = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).resolve().parent
    packets = report.index(Path(sys.argv[1]))
    for mode in ["backend", "video"]:
        print(mode)
        compare(list(map(json.loads, (folder / f"{mode}.jsonl").read_text().splitlines())),
                packets, mode == "video")

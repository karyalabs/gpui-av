"""Summarize complete E20 runs without mixing RSS and proportional memory."""
import argparse
import json
from pathlib import Path
from statistics import median

FIELDS = ("rss_kib", "private_kib", "pss_kib", "anonymous_pss_kib", "file_pss_kib", "shmem_pss_kib")


def summarize(path):
    with path.open() as stream:
        rows = [r for r in map(json.loads, stream) if "median" not in r]
    reference = rows and "player" in rows[0]
    key = "player" if reference else "build"
    a, b = ("mpv", "gpui") if reference else ("before", "after")
    if [r.get(key) for r in rows] != [a, b, b, a] * 2:
        raise ValueError(f"{path}: incomplete or unordered pairs")
    for name in (a, b):
        group = [r for r in rows if r[key] == name]
        summary = {"series": path.stem, key: name}
        if any("executable_pss_kib" in row for row in rows):
            sizes = {row.get("binary_bytes") for row in group}
            samples = [row.get("executable_pss_kib") for row in group]
            if len(sizes) != 1 or not all(isinstance(x, int) and x > 0 for x in [*sizes, *samples]):
                raise ValueError(f"{path}: missing or inconsistent executable measurements")
            summary["binary_bytes"] = sizes.pop()
            summary["executable_pss_mib"] = round(median(samples) / 1024, 2)
        for phase in ("active_memory", "released_memory"):
            samples = [r[phase] for r in group]
            for sample in samples:
                if not 0 <= sample["private_kib"] <= sample["pss_kib"] <= sample["rss_kib"]:
                    raise ValueError(f"{path}: inconsistent memory counters")
            summary[phase] = {
                field.replace("_kib", "_mib"): round(median(values) / 1024, 2)
                for field in FIELDS
                if None not in (values := [s[field] for s in samples])
            }
        for field in ("cpu_percent", "paused_cpu_percent", "rss_mib", "video_fps",
                      "playing_ms", "first_picture_ms", "first_clock_ms", "seek_ms",
                      "seek_p95_ms", "max_drift_ms", "end_avsync_ms"):
            if field in group[0]:
                summary[field] = round(median(r[field] for r in group), 2)
        for field in ("presented", "dropped", "unmounted", "frame-drop-count", "decoder-frame-drop-count"):
            if field in group[0]:
                summary[field] = sum(r[field] for r in group)
        yield summary


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("results", type=Path, nargs="+")
    for path in parser.parse_args().results:
        for row in summarize(path):
            print(json.dumps(row))

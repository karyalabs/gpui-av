"""Check lifecycle observations and report paired memory changes in MiB."""
import json
from pathlib import Path
from statistics import median
import sys


def rows(path):
    with path.open() as stream:
        data = [r for r in map(json.loads, stream) if "build" in r]
    if [r["build"] for r in data] != ["before", "after", "after", "before"] * 2:
        raise ValueError(f"{path}: incomplete comparisons")
    return data


def summarize(root):
    hidden = rows(root / "clipped.jsonl")
    visible = rows(root / "visible.jsonl")
    for r in hidden:
        if (r["presented"] or r["renders"] or r["drops_on_return"]
                or r["paused_redraws"] != 1 or r["return_pts_ms"] != 8000
                or not r["resumed"] or not r["transport_renders"] or not r["unmounted"]):
            raise ValueError(f"unexpected return or hidden work: {r}")
    for r in visible:
        errors = r["seek_picture_error_ms"]
        if len(errors) != 20 or any(e is None or abs(e) >= 1000/24 for e in errors):
            raise ValueError(f"missing or inaccurate seek: {errors}")
    for mode, runs in (("clipped", hidden), ("visible", visible)):
        for build in ("before", "after"):
            group = [r for r in runs if r["build"] == build]
            result = dict(mode=mode, build=build)
            for key in ("cpu_percent", "rss_mib", "first_picture_ms", "paused_cpu_percent",
                        "seek_p95_ms", "after_drop_mib", "max_drift_ms"):
                if key in group[0]:
                    result[key] = round(median(r[key] for r in group), 2)
            for key in ("presented", "dropped", "unmounted"):
                result[key] = sum(r[key] for r in group)
            if mode == "clipped":
                for key in ("pss_kib", "anonymous_pss_kib", "shmem_pss_kib", "file_pss_kib"):
                    change = [r["clipped_memory"][key] - r["visible_memory"][key] for r in group]
                    result[key[:-4] + "_change_mib"] = round(median(change)/1024, 2)
            yield result


if __name__ == "__main__":
    for result in summarize(Path(sys.argv[1]) if sys.argv[1:] else Path(__file__).parent):
        print(json.dumps(result))

"""Compare E58 loss attribution and memory within matched pairs."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
video = runpy.run_path(str(HERE.parent / "e45-sampling/audit.py"))
loss = runpy.run_path(str(HERE.parent / "e55-drops/diagnose.py"))


def memory(pairs):
    for phase in ("active_memory", "released_memory"):
        for key in ("pss_kib", "anonymous_pss_kib", "private_kib"):
            samples = [[p[label][phase][key] / 1024 for p in pairs]
                       for label in ("before", "after")]
            delta = [b - a for a, b in zip(*samples, strict=True)]
            print(phase, key.replace("_kib", " MiB"),
                  *(round(median(x), 2) for x in [*samples, delta]),
                  "lower in", sum(d < 0 for d in delta))


def report(folder):
    index = video["e44"]["video"]["timestamps"]()
    pooled = []
    for name in ("first", "repeat"):
        rows = list(map(json.loads, (folder / f"{name}.jsonl").read_text().splitlines()))
        pairs = video["audit"](rows, index)
        video["summarize"](pairs)
        pooled.extend(pairs)
    print("pooled")
    video["summarize"](pooled)
    for label in ("before", "after"):
        counts = [loss["validate"](p[label]) for p in pooled]
        print(label, dict(zip(loss["STAGES"], map(sum, zip(*counts, strict=True)), strict=True)))
    memory(pooled)
    print("backend")
    rows = [r for r in map(json.loads, (folder / "backend.jsonl").read_text().splitlines())
            if "median" not in r]
    if [r["build"] for r in rows] != loss["sound"]["TRIALS"]:
        raise ValueError("incomplete backend trials")
    if any(r["audio"] or r["image_copies"] or r["presented"] or not r["unmounted"]
           or r["backend"] != "gstreamer" or abs(r["media_seconds"] - 10) > .5 for r in rows):
        raise ValueError("unexpected backend session")
    memory([{r["build"]: r for r in rows[i:i+2]} for i in range(0, len(rows), 2)])
    for name in ("before", "after"):
        group = [r for r in rows if r["build"] == name]
        for key in ("cpu_percent", "rss_mib", "playing_ms", "paused_cpu_percent",
                    "seek_ms", "after_drop_mib"):
            print(name, key, round(median(r[key] for r in group), 3))
        print(name, "dropped", sum(r["dropped"] for r in group),
              "unmounted", sum(r["unmounted"] for r in group))


if __name__ == "__main__":
    report(Path(sys.argv[1]) if len(sys.argv) > 1 else HERE)

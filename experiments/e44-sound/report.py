"""Recheck audio evidence and visible packet delivery for each E44 trial."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
audio = runpy.run_path(str(HERE.parent / "e43-audio/summary.py"))
video = runpy.run_path(str(HERE.parent / "e35-accounting/compare.py"))


def validate(row, index):
    if "boundary" in row:
        raise ValueError("deliberate boundary stall")
    if not 9.5 <= row["media_seconds"] <= 10.5:
        raise ValueError("bad media time")
    if not 3_000_000_000 <= row["start_picture_ns"] < 3_083_333_333:
        raise ValueError("different scene after warmup")
    delta = audio["soundtrack"](row)
    if row["player"] == "mpv":
        if (row["audio"] or row["ao"] != "pulse" or row["vo"] != "x11"
                or row["hwdec"] != "no" or row["window"] != [800, 530]):
            raise ValueError("unexpected reference route")
        return delta, {}
    if len(row["seek_picture_error_ms"]) != 20 or len(row["seek_samples_ms"]) != 20:
        raise ValueError("incomplete seek series")
    return delta, video["audit"](row, index)


def report(rows, index):
    order = [r["player"] for r in rows]
    if order not in (audio["REFERENCES"], audio["TRIALS"]):
        raise ValueError("incomplete series")
    for field in ("cpu_percent", "rss_mib"):
        pairs = [{r["player"]: r[field] for r in rows[i:i+2]} for i in range(0, len(rows), 2)]
        changes = [p[order[1]] - p[order[0]] for p in pairs]
        print(field, "paired median change", round(median(changes), 3),
              "lower in", sum(d < 0 for d in changes), "pairs")
    for name in order[:2]:
        group = [r for r in rows if r["player"] == name]
        results = [validate(r, index) for r in group]
        print(name, "absolute sample changes", [delta for delta, _ in results])
        print("min correlation", min(m["correlation"] for r in group for m in r["matches"]))
        fields = ["cpu_percent", "rss_mib", "paused_cpu_percent", "media_seconds"]
        if name == "mpv":
            fields += ["first_clock_ms", "seek_ms", "end_avsync_ms"]
            for key in ("frame-drop-count", "decoder-frame-drop-count"):
                print(key, sum(r[key] for r in group))
        else:
            fields += ["first_picture_ms", "seek_p95_ms", "max_drift_ms", "after_drop_mib"]
            print("spans", [a["span"] for _, a in results],
                  "residuals", [a["residual"] for _, a in results])
            print("inexact seeks", sum(e != 0 for r in group for e in r["seek_picture_error_ms"]))
            for key in ("presented", "dropped", "seek_dropped"):
                print(key, sum(r[key] for r in group))
        print("CPU runs", [round(r["cpu_percent"], 2) for r in group])
        for key in fields:
            print(key, round(median(r[key] for r in group), 3))
        for key in ("service", "capture", "player_and_service"):
            print("8s", key, round(median(r["monitor"]["cpu"][key] for r in group), 3))


if __name__ == "__main__":
    index = video["timestamps"]()
    for path in list(map(Path, sys.argv[1:])) or [HERE / "reference.jsonl", HERE / "variant.jsonl"]:
        report([json.loads(line) for line in path.read_text().splitlines()], index)

"""Check the complete E43 series and summarize paired output."""
import json
from pathlib import Path
from statistics import median
import sys

REFERENCES = ["mpv", "gpui", "gpui", "mpv"] * 2
TRIALS = ["before", "after", "after", "before"] * 2


def validate(row):
    if not row["audio"] or not 9.5 <= row["media_seconds"] <= 10.5:
        raise ValueError("invalid audio clock")
    if row["player"] == "mpv":
        if row["ao"] != "pulse":
            raise ValueError("mpv route changed")
    elif (row["backend"] != "gstreamer" or row["presented"] or row["unmounted"]):
        raise ValueError("unexpected backend or video activity")
    return soundtrack(row)


def soundtrack(row):
    if row["monitor"]["stream"] != "float32le 2ch 22050Hz":
        raise ValueError("unexpected stream format")
    matches = row["matches"]
    if ([m["second"] for m in matches] != [4, 9]
            or not all(.9 <= m["correlation"] <= 1.000001 for m in matches)):
        raise ValueError("soundtrack mismatch")
    return abs(matches[1]["offset_samples"] - matches[0]["offset_samples"])


def report(rows):
    order = [r["player"] for r in rows]
    if order not in (REFERENCES, TRIALS, TRIALS * 2):
        raise ValueError("incomplete or reordered series")
    for name in order[:2]:
        group = [row for row in rows if row["player"] == name]
        print(name, "absolute sample changes", [validate(r) for r in group])
        print("min correlation", min(m["correlation"] for r in group for m in r["matches"]))
        for k in ["cpu_percent", "rss_mib", "paused_cpu_percent", "seek_ms", "media_seconds",
                  *(["first_clock_ms"] if name == "mpv" else ["playing_ms", "after_drop_mib"])]:
            print(k, round(median(r[k] for r in group), 4))
        if order[:len(TRIALS)] == TRIALS:
            print("paused switches", [r["paused_switches"] for r in group])
        for k in ("player", "service", "capture", "player_and_service"):
            print("8s", k, round(median(r["monitor"]["cpu"][k] for r in group), 4))


if __name__ == "__main__":
    paths = list(map(Path, sys.argv[1:])) or [Path(__file__).with_name("pairs.jsonl")]
    report([json.loads(line) for path in paths for line in path.read_text().splitlines()])

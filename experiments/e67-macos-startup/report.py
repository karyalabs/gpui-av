"""Summarize timestamp traces from run.sh. Durations are in milliseconds."""
import csv
import math
import statistics
import sys
from pathlib import Path

EVENTS = ("main open created opened ready clock available paint decoded surface request "
          "layer hidden occluded visible background click focused covered capture "
          "picture reveal stop").split()


def read(path):
    batch, mode, capture, engine = path.name.split("-")
    events = {}
    gaps = []
    for line in path.read_text().splitlines():
        fields = line.split()
        if len(fields) != 2:
            continue
        key, value = fields
        if key == "gap":
            gaps.append(int(value))
        elif key in EVENTS or key in ("launch", "modal", "ax_unknown", "capture_error"):
            events.setdefault(key, []).append(float(value))
    if not events.get("stop") or not events.get("launch"):
        raise ValueError(f"incomplete run: {path}")
    start = events["launch"][0]
    row = dict(engine=engine, batch=batch, mode=mode, stream=capture)
    for key in EVENTS:
        row[key] = round(1000 * (min(events[key]) - start)) if key in events else ""
    row["max_gap_over_45"] = max(gaps, default="")
    for key in ("modal", "ax_unknown", "capture_error"):
        row[key] = len(events.get(key, []))
    return row


def cohort(row):
    if row["mode"] != "background":
        return row["mode"]
    first = (int(row["batch"]) <= 5) == (row["stream"] == "capture")
    return "first" if first else "background"


def report(rows):
    for engine in ("gpui", "native"):
        trials = [r for r in rows if r["engine"] == engine]
        warm = [r for r in trials if cohort(r) in ("background", "focus")]
        groups = {mode: [r for r in trials if cohort(r) == mode]
                  for mode in ("first", "background", "focus", "covered")}
        groups["uncovered"] = [r for r in trials if r["mode"] != "covered"]
        groups["warm"] = warm
        for stream in ("capture", "off"):
            groups["warm-" + stream] = [r for r in warm if r["stream"] == stream]
        for group, selected in groups.items():
            if not selected:
                continue
            print(engine, group, len(selected))
            for key in ("main", "open", "ready", "clock", "available", "paint", "decoded",
                        "surface", "surface-open", "layer", "picture", "surface-reveal", "picture-reveal"):
                a, _, b = key.partition("-")
                data = sorted(int(r[a]) - (int(r[b]) if b else 0) for r in selected
                              if r[a] != "" and (not b or r[b] != ""))
                if data:
                    print(key, len(data), statistics.median(data),
                          data[math.ceil(.95 * len(data)) - 1], max(data))


if __name__ == "__main__":
    source = Path(sys.argv[1])
    if source.is_dir():
        rows = [read(path) for path in sorted(source.glob("*-*-*-*"))]
        with open(sys.argv[2], "w", newline="") as output:
            writer = csv.DictWriter(output, fieldnames=rows[0], lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
    else:
        with source.open() as source_file:
            rows = list(csv.DictReader(source_file))
    report(rows)
    expected = {(engine, str(batch), mode, stream)
                for engine in ("gpui", "native")
                for batch in range(1, 11)
                for mode in (("background", "focus", "covered") if batch <= 5 else ("background",))
                for stream in ("capture", "off")}
    observed = {(r["engine"], r["batch"], r["mode"], r["stream"]) for r in rows}
    if observed != expected or len(rows) != len(expected):
        sys.exit("Expected 80 distinct trials from run.sh")
    failures = []
    for row in rows:
        required = ["main", "open", "opened", "ready", "clock", "visible", "stop"]
        if row["engine"] == "gpui":
            required += ["paint", "decoded", "surface", "request"]
        else:
            required += ["layer"]
        if row["mode"] == "covered":
            required += ["covered", "reveal"]
        elif row["mode"] == "focus":
            required += ["focused"]
        else:
            required += ["background"]
        if row["stream"] == "capture":
            required += ["capture", "picture"]
        missing = [name for name in required if row[name] == ""]
        if int(row["capture_error"]):
            missing.append("capture failed")
        if missing:
            failures.append((row["engine"], row["batch"], row["mode"], row["stream"], missing))
    print("Runs", len(rows), "missing observations", failures)
    if failures:
        sys.exit(1)

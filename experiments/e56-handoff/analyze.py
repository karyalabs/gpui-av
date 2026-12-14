"""Join E56 handoff records to measured playback intervals only."""
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent


def groups(lines):
    events = []
    for line in lines:
        if line.startswith("E56 "):
            _, old, new, elapsed, age = line.split()
            events.append(tuple(map(int, (old, new, elapsed, age))))
        elif " frames copied at " in line:
            yield events
            events = []
        else:
            raise ValueError("unexpected trace line")
    if events:
        raise ValueError("missing session boundary")


def active(row, events):
    selected = []
    for old, new, elapsed, age in events:
        if row["start_picture_ns"] < old < new <= row["end_picture_ns"]:
            if elapsed < 0 or not -1 <= age <= elapsed:
                raise ValueError("invalid queue timing")
            selected.append((elapsed, age))
    if len(selected) != row["frame_drops"]["replaced"]:
        raise ValueError("trace and replacement count disagree")
    return selected


def marker(age):
    if age < 0:
        return "absent"
    return "positive" if age else "zero"


def report(folder):
    audit = runpy.run_path(str(Path("experiments/e55-drops/diagnose.py")))
    index = audit["packet"]["timestamps"]()
    for name, expected in (
        ("stock", audit["sound"]["TRIALS"]),
        ("controls", audit["ORDER"]),
        ("repeat", ["repeat"] * 8),
    ):
        rows = list(map(json.loads, (folder / f"{name}.jsonl").read_text().splitlines()))
        if [r.get("case", r.get("player")) for r in rows] != expected:
            raise ValueError("missing or reordered sessions")
        traces = groups((folder / f"{name}.txt").read_text().splitlines())
        cases = {}
        for row, events in zip(rows, traces, strict=True):
            audit["validate"](row)
            case = row.get("case", row.get("player"))
            if case != "process":
                audit["sound"]["soundtrack"](row)
            if len(row["seek_picture_error_ms"]) != 20 or any(row["seek_picture_error_ms"]):
                raise ValueError("incomplete or inaccurate seeks")
            times = []
            if case == "before":
                if events:
                    raise ValueError("instrumented baseline")
            else:
                times = active(row, events)
            cases.setdefault(case, []).append((row, times))
        for case, runs in cases.items():
            events = [event for _, times in runs for event in times]
            rows = [r for r, _ in runs]
            print(case, "cpu rss", *(round(median(r[k] for r in rows), 2)
                                      for k in ("cpu_percent", "rss_mib")),
                  "submitted losses replaced", sum(r["presented"] for r in rows),
                  sum(r["dropped"] for r in rows), sum(r["frame_drops"]["replaced"] for r in rows),
                  "intervals", sum(audit["packet"]["audit"](r, index)["span"] for r in rows))
            print("  packet residuals", [audit["packet"]["audit"](r, index)["residual"]
                                          for r in rows])
            print("  traced replacements by run", [len(times) for _, times in runs])
            for mark in ("absent", "zero", "positive"):
                samples = [t for t, age in events if marker(age) == mark]
                if samples:
                    # Fixed 24 fps clip. Compare to half a nominal frame period.
                    print("  mark", mark, "count", len(samples),
                          "short", sum(t * 48 < 1_000_000 for t in samples),
                          "at least 40 ms", sum(t >= 40_000 for t in samples),
                          "median us", median(samples))


if __name__ == "__main__":
    report(Path(sys.argv[1]) if len(sys.argv) > 1 else HERE)

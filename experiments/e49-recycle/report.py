"""Verify the candidate really reuses frames before comparing playback."""
from pathlib import Path
import re
import runpy
import sys

HERE = Path(__file__).resolve().parent
e47 = runpy.run_path(str(HERE.parent / "e47-frame-move/report.py"))
REUSE = re.compile(r"gpui-av-gstreamer: (\d+) reuses")


def counters(rows, log):
    counts = []
    pending = None
    for line in log.splitlines():
        if m := REUSE.fullmatch(line):
            if pending is not None:
                raise ValueError("duplicate reuse count")
            pending = int(m[1])
        elif m := e47["PROFILE"].fullmatch(line):
            if len(counts) >= len(rows):
                raise ValueError("extra timing record")
            candidate = rows[len(counts)]["player"] == "after"
            if candidate != (pending is not None):
                raise ValueError("unexpected build order")
            if candidate and not 0 < pending < int(m[1]):
                raise ValueError("missing reuse or impossible count")
            counts.append((pending, int(m[1])))
            pending = None
    if pending is not None or len(counts) != len(rows):
        raise ValueError("incomplete timing records")
    return [(reuse, copies) for reuse, copies in counts if reuse is not None]


def pictures(a, b):
    if a != b or [r["seconds"] for r in a] != [4, 12, 7]:
        raise ValueError("different or missing caption pictures")
    for row in a:
        if (not all(re.fullmatch("[0-9a-f]{64}", row[k]) for k in ("embedded", "sidecar", "empty"))
                or row["embedded"] != row["sidecar"]
                or (row["empty"] == row["embedded"]) != (row["seconds"] == 7)):
            raise ValueError("unexpected caption visibility")


if __name__ == "__main__":
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE
    names = ("paired", "repeat")
    for name in names:
        rows = e47["read"](root / (name + ".jsonl"))
        totals = counters(rows, (root / (name + ".txt")).read_text())
        print(name, "all attempts reused / copied", *map(sum, zip(*totals)))
    a, b = (e47["read"](root / (n + "-pixels.jsonl")) for n in ("stock", "recycled"))
    pictures(a, b)
    e47["playback"](root, names)

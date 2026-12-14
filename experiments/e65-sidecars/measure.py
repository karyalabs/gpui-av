"""Generate timed text, measure three lookups, compare all digests."""
from pathlib import Path
from statistics import median
import runpy
import subprocess
import sys


def stamp(s):
    return f"{s//3600:02}:{s//60%60:02}:{s%60:02}.000"


def generate(path, n, nested):
    with path.open("w") as out:
        out.write("WEBVTT\n\n")
        for i in range(n):
            duration = 4 if nested and i % 17 == 0 else 1
            out.write(f"{stamp(i)} --> {stamp(i+duration)}\nLine {i}\n\n")


def measure(d):
    for name, n, nested in (("short", 120, False), ("film", 7200, False),
                            ("nested", 7200, True), ("long", 36000, True)):
        path = d / (name + ".vtt")
        generate(path, n, nested)
        digests = set()
        for version in ["before", "after", "after", "before"] * 2:
            rows = subprocess.check_output([d / version, path], text=True)
            for row in rows.splitlines():
                digests.add(row.split()[-1])
                print(name, version, row)
        if len(digests) != 1:
            raise ValueError(name)


def report(lines):
    groups = {}
    for line in lines:
        name, version, mode, parse, ns, peak, digest = line.split()
        groups.setdefault((name, version, mode), []).append((int(parse), int(ns), int(peak)))
    for key, rows in groups.items():
        assert len(rows) == 4
        print(*key, *map(median, zip(*rows)))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--report"]:
        directory = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).resolve().parent
        report((directory / "results.txt").read_text().splitlines())
        runpy.run_path("experiments/e62-loading/warm.py")["report"](directory, "baseline / bounded")
    elif len(sys.argv) > 1:
        measure(Path(sys.argv[1]).resolve())
    else:
        report(sys.stdin)

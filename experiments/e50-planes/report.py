"""Reject silent packed fallback in the planar comparison."""
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent
backend = runpy.run_path(str(HERE.parent / "e41-combined/summary.py"))
video = runpy.run_path(str(HERE.parent / "e47-frame-move/report.py"))
PREFIX = "gpui-av-gstreamer: negotiated appsink-"
STOCK = "bgra format=BGRA caps=memory:SystemMemory"
PLANAR = "i420-or-bgra format=I420 caps=memory:SystemMemory"


def routes(labels, log):
    expected = {"before": STOCK, "after": PLANAR}
    actual = []
    current = []
    for line in log.splitlines():
        if line.startswith(PREFIX):
            current.append(line.removeprefix(PREFIX))
        if video["PROFILE"].fullmatch(line):
            if len(set(current)) != 1:
                raise ValueError("missing or changing video format")
            actual.append(current[0])
            current.clear()
    if current or actual != [expected[label] for label in labels]:
        raise ValueError("unexpected route or incomplete series")


if __name__ == "__main__":
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE
    for path in (root / "overlap", root):
        print("windowless", path.name)
        backend["summary"](backend["load"](path, False, None), False)
    names = ("paired", "repeat")
    for name in names:
        rows = video["read"](root / (name + ".jsonl"))
        routes([row["player"] for row in rows], (root / (name + ".txt")).read_text())
    routes(["before"]*3 + ["after"]*3, (root / "display-routes.txt").read_text())
    video["playback"](root, names)

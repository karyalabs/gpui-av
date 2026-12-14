"""Apply E47's timing checks and E45's paired audit to E48."""
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent

if __name__ == "__main__":
    report = runpy.run_path(str(HERE.parent / "e47-frame-move/report.py"))
    report["playback"](Path(sys.argv[1]) if len(sys.argv) > 1 else HERE, ("paired", "repeat"))

"""Reuse the pinned renderer archive, applying only the E18 shader change."""
from pathlib import Path
import runpy
import sys

here = Path(__file__).resolve().parent
prepare = runpy.run_path(str(here.parents[1] / "scripts/prepare-gpui.py"))["prepare"]
if len(sys.argv) != 2:
    raise SystemExit("Supply a fresh directory for the renderer")
prepare(Path(sys.argv[1]), True, here / "level.patch")

"""Apply the E24 change to a verified copy of GPUI, optionally logging batch selection."""
import argparse
from pathlib import Path
import runpy

here = Path(__file__).resolve().parent
prepare = runpy.run_path(str(here.parents[1] / "scripts/prepare-gpui.py"))["prepare"]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("destination", type=Path)
parser.add_argument("--trace", action="store_true", help="log image batches for validation only")
args = parser.parse_args()
prepare(args.destination, True, here / "simple.patch")
if args.trace:
    renderer = args.destination / "src/wgpu_renderer.rs"
    text = renderer.read_text()
    marker = "let pipeline = if plain {"
    if text.count(marker) != 1:
        raise SystemExit("Unexpected batch selection code")
    renderer.write_text(text.replace(marker, 'eprintln!("E24 plain={plain}");\n                        ' + marker))

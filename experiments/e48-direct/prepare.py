"""Patch a private copy of the locked GPUI renderer for E48 only."""
import argparse
from pathlib import Path
import runpy

HERE = Path(__file__).resolve().parent


def trace(path):
    src = path.read_text()
    for label, marker in (
        ("direct", "            Self::write_tile(&self.queue, texture, bounds, bytes);"),
        ("fallback", "        let data = self\n            .storage"),
    ):
        if src.count(marker) != 1:
            raise ValueError(f"expected one {label} marker")
        line = f'        eprintln!("E48 {label} {{}}x{{}}", bounds.size.width.0, bounds.size.height.0);'
        src = src.replace(marker, line + "\n" + marker)
    path.write_text(src)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--trace", action="store_true", help="log uploads outside timed runs")
    args = parser.parse_args()
    helper = runpy.run_path(str(HERE.parents[1] / "scripts/prepare-gpui.py"))
    helper["prepare"](args.destination, True, HERE / "direct.patch")
    if args.trace:
        trace(args.destination / "src/wgpu_atlas.rs")

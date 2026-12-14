"""Layer the sampling experiment on E19 with E25 mask sizing."""
from pathlib import Path
import argparse
import runpy

HERE = Path(__file__).resolve().parent


def prepare(destination):
    helper = runpy.run_path(str(HERE.parents[1] / "scripts/prepare-gpui.py"))
    helper["prepare"](destination, True, HERE.parent / "e19-opaque/opaque.patch", HERE / "sample.patch")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    prepare(parser.parse_args().destination)

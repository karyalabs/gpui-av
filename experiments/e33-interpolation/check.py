"""Check GPUI sprite interpolation on a dedicated X11 display."""
import argparse
from hashlib import sha256
from pathlib import Path
import runpy

capture = runpy.run_path(str(Path(__file__).resolve().parents[1] / "e19-opaque/check.py"))["capture"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stock", type=Path)
    parser.add_argument("linear", type=Path)
    parser.add_argument("--pattern", action="store_true", help="also require scaled patterns")
    args = parser.parse_args()
    hashes = set()
    cases = [(), ("--grayscale",)]
    if args.pattern:
        cases.extend([("--pattern",), ("--pattern", "--grayscale")])
    for flags in cases:
        stock, _ = capture(args.stock, *flags)
        linear, _ = capture(args.linear, *flags)
        digest = sha256(stock).hexdigest()
        if digest in hashes:
            raise RuntimeError("fixture did not change with arguments")
        hashes.add(digest)
        changed = sum(a != b for a, b in zip(stock, linear))
        print(flags, "stock RGB SHA-256", digest, "changed channels", changed, flush=True)
        if changed:
            raise RuntimeError("pixel mismatch")


if __name__ == "__main__":
    main()

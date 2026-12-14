"""Compare stock, patched and instrumented pixels on a dedicated Xvfb server."""
import argparse
import hashlib
from pathlib import Path
import runpy

fixture = runpy.run_path(str(Path(__file__).resolve().parents[1] / "e19-opaque/check.py"))
capture, pixel = fixture["capture"], fixture["pixel"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("stock", "patched", "trace"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    for flags, expected in [((), 4), (("--grayscale",), 3)]:
        original, _ = capture(args.stock, *flags)
        candidate, _ = capture(args.patched, *flags)
        traced, log = capture(args.trace, *flags)
        if original != candidate or original != traced:
            raise RuntimeError("window pixels changed")
        color = pixel(original, 320, 40)
        packed = pixel(original, 320, 440)
        if len(set(color)) == 1 or (len(set(packed)) != 1 if flags else packed != color):
            raise RuntimeError("expected a colored first strip and optional grayscale last strip")
        plain = log.count(b"E24 plain=true")
        regular = log.count(b"E24 plain=false")
        if not plain or plain * (6 - expected) != regular * expected:
            raise RuntimeError(f"unexpected batches: {plain} plain, {regular} regular")
        print("grayscale", bool(flags), "RGB SHA-256", hashlib.sha256(original).hexdigest(),
              "plain batches", plain, "regular batches", regular)


if __name__ == "__main__":
    main()

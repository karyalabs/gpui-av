"""Exercise the dedicated texture path with scaled, clipped, nonuniform pixels."""
from hashlib import sha256
from pathlib import Path
import runpy
import sys

fixture = runpy.run_path(str(Path(__file__).resolve().parents[1] / "e19-opaque/check.py"))
capture, pixel = fixture["capture"], fixture["pixel"]


def check(stock, candidate):
    for extra in ((), ("--grayscale",), ("--layers",)):
        flags = ("--pattern", "--dedicated", *extra)
        a, b = (capture(path, *flags)[0] for path in (stock, candidate))
        if a != b:
            raise ValueError(f"{flags}: {sum(x != y for x, y in zip(a, b))} changed channels")
        colors = {pixel(a, x, 20) for x in range(640)}
        if len(colors) < 64 or (all(r == g == b for r, g, b in colors) != ("--grayscale" in flags)):
            raise ValueError(f"missing pattern or wrong color mode for {flags}")
        print(flags, "RGB SHA-256", sha256(a).hexdigest(), "changed channels 0", flush=True)


if __name__ == "__main__":
    _, stock, candidate = sys.argv
    check(Path(stock), Path(candidate))

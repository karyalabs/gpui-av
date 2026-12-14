"""Check painter order on overlapping images and rectangles in a GPUI window."""
from hashlib import sha256
from pathlib import Path
import runpy
import sys

fixture = runpy.run_path(str(Path(__file__).resolve().parents[1] / "e19-opaque/check.py"))
capture, pixel = fixture["capture"], fixture["pixel"]


def check(stock, candidate):
    green = (40, 200, 90)
    purple = (103, 57, 181)
    if pixel(stock, 45, 60) != green or pixel(stock, 160, 150) != purple:
        raise ValueError("missing opaque layers")
    if pixel(stock, 220, 150) == purple or pixel(stock, 445, 90) == pixel(stock, 430, 90):
        raise ValueError("missing translucent overlay or clipping")
    if pixel(stock, 180, 125) == green:
        raise ValueError("missing foreground image")
    if stock != candidate:
        raise ValueError(f"{sum(x != y for x, y in zip(stock, candidate))} changed channels")
    print("layered RGB SHA-256", sha256(stock).hexdigest(), "changed channels 0")


if __name__ == "__main__":
    _, a, b = sys.argv
    check(*(capture(Path(path), "--pattern", "--layers")[0] for path in (a, b)))

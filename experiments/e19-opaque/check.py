"""Compare actual window pixels on a dedicated Xvfb display at scale 1."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import time


def capture(binary, *args):
    with subprocess.Popen([binary.resolve(), *args], stderr=subprocess.PIPE) as app:
        try:
            time.sleep(2)
            tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
            windows = re.findall(r"^\s*(0x[0-9a-f]+) .+? 640x480[+-]", tree, re.MULTILINE)
            if len(windows) != 1:
                raise RuntimeError(f"Expected one 640x480 test window on a dedicated display: {tree}")
            pixels = subprocess.check_output(
                ["import", "-window", windows[0], "-depth", "8", "rgb:-"], timeout=5
            )
            _, log = app.communicate(timeout=8)
            if app.returncode or len(pixels) != 640 * 480 * 3:
                raise RuntimeError(f"Invalid capture: {len(pixels)} bytes, {log}")
            return pixels, log
        finally:
            if app.poll() is None:
                app.terminate()


def pixel(pixels, x, y):
    offset = 3 * (640 * y + x)
    return tuple(pixels[offset:offset + 3])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("stock", "patched", "trace"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    stock, _ = capture(args.stock)
    patched, _ = capture(args.patched)
    traced, log = capture(args.trace)
    if stock != patched or stock != traced:
        raise RuntimeError("RGB output differs from stock GPUI")
    foreground = pixel(stock, 320, 40)
    background = pixel(stock, 0, 120)
    faded = pixel(stock, 320, 280)
    if (foreground == background or faded in (foreground, background)
            or pixel(stock, 639, 120) != foreground
            or pixel(stock, 639, 239) != background
            or pixel(stock, 0, 320) != background
            or pixel(stock, 320, 440) != foreground):
        raise RuntimeError("Expected opaque, alpha ramp, last transparent pixel, fade, radius and packed image")
    direct = log.count(b"E19 replace=true")
    blended = log.count(b"E19 replace=false")
    if not direct or blended != direct * 5:
        raise RuntimeError(f"Unexpected batch counts: {direct} direct, {blended} blended")
    print("stock, patched and traced RGB SHA-256", hashlib.sha256(stock).hexdigest())
    print("foreground, background, faded", foreground, background, faded)
    print("direct and blended batches", direct, blended)


if __name__ == "__main__":
    main()

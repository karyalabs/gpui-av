"""Verify the caption, panel and exposed video against the stock four-second picture."""
from hashlib import sha256
from pathlib import Path
import re
import runpy
import subprocess
import sys
import threading

audit = runpy.run_path(str(Path(__file__).resolve().parents[1] / "e35-accounting/compare.py"))
TOP = 800 * 225 * 3
PANEL = bytes.fromhex("25425e") * (800 * 225)


def capture():
    tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True, timeout=3)
    windows = re.findall(r"^\s*(0x[0-9a-f]+) .+? 800x530[+-]", tree, re.MULTILINE)
    if len(windows) != 1:
        raise RuntimeError("expected one 800x530 test window")
    pixels = subprocess.check_output(
        ["import", "-window", windows[0], "-depth", "8", "rgb:-"], timeout=3)
    if len(pixels) != 800 * 530 * 3:
        raise RuntimeError("wrong capture dimensions")
    return pixels


def sample(binary, mode):
    args = [binary.resolve(), audit["CLIP"], "--occlusion", mode, "--pixels"]
    with subprocess.Popen(args, stdout=subprocess.PIPE) as app:
        watchdog = threading.Timer(20, app.kill)
        watchdog.start()
        try:
            pictures = {}
            for stage in ("caption", "plain"):
                if app.stdout.readline().decode().strip() != stage:
                    raise ValueError("unexpected stage")
                pictures[stage] = capture()
            if app.wait(timeout=5):
                raise RuntimeError("probe failed")
            return pictures
        finally:
            watchdog.cancel()
            if app.poll() is None:
                app.kill()


def check(ref, frames, mode):
    for stage, pixels in frames.items():
        expected = ref[stage] if mode == "open" else PANEL + ref[stage][TOP:]
        mismatch = sum(a != b for a, b in zip(pixels, expected))
        print(stage, sha256(pixels).hexdigest(), "changed channels", mismatch, flush=True)
        if mismatch:
            raise ValueError("panel, controls or picture mismatch")
    if frames["caption"][TOP:2*TOP] == frames["plain"][TOP:2*TOP]:
        raise ValueError("missing visible caption")


if __name__ == "__main__":
    _, stock, painter = sys.argv
    audit["timestamps"]()
    reference = None
    for label, binary in (("stock", stock), ("painter", painter)):
        for mode in ("open", "covered", "clipped"):
            frames = sample(Path(binary), mode)
            print(label, mode)
            if reference is None:
                reference = frames
            check(reference, frames, mode)

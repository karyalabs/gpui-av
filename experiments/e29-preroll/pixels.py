"""Verify embedded text against a sidecar in a dedicated 1x Xvfb session."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import threading


def capture():
    tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
    windows = re.findall(r"^\s*(0x[0-9a-f]+) .+? 800x530[+-]", tree, re.MULTILINE)
    if len(windows) != 1:
        raise RuntimeError("expected one 800x530 test window")
    pixels = subprocess.check_output(
        ["import", "-window", windows[0], "-depth", "8", "rgb:-"], timeout=3)
    if len(pixels) != 800 * 530 * 3:
        raise RuntimeError("invalid window dimensions")
    # Ignore the controls, whose subtitle state changes with the sidecar.
    return hashlib.sha256(pixels[:800 * 450 * 3]).hexdigest()


binary, film = map(Path, sys.argv[1:3])
args = [binary.resolve(), film, "--captions", film.with_name("text.srt")]
with subprocess.Popen(args, stdout=subprocess.PIPE) as app:
    watchdog = threading.Timer(60, app.kill)
    watchdog.start()
    try:
        for target in (4, 12, 7):
            hashes = {}
            for stage in ("embedded", "sidecar", "empty"):
                row = json.loads(app.stdout.readline())
                if row != {"stage": stage, "seconds": target}:
                    raise RuntimeError(f"unexpected stage {row}")
                hashes[stage] = capture()
            print(json.dumps({"seconds": target, **hashes}), flush=True)
            if (hashes["sidecar"] == hashes["empty"]) != (target == 7):
                raise RuntimeError("invalid sidecar reference")
            if "--check" in sys.argv and hashes["embedded"] != hashes["sidecar"]:
                raise RuntimeError(f"wrong caption at {target} seconds")
        if not json.loads(app.stdout.readline())["seek_captions"] or app.wait(timeout=5):
            raise RuntimeError("probe failed")
    finally:
        watchdog.cancel()
        if app.poll() is None:
            app.kill()

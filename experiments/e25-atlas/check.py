"""Compare GPUI mask resource costs and exact window pixels on dedicated Xvfb."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import threading


def capture():
    tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
    windows = re.findall(r"^\s*(0x[0-9a-f]+) .+? 800x530[+-]", tree, re.MULTILINE)
    if len(windows) != 1:
        raise RuntimeError(f"expected one 800x530 test window: {tree}")
    pixels = subprocess.check_output(
        ["import", "-window", windows[0], "-depth", "8", "rgb:-"], timeout=3)
    if len(pixels) != 800 * 530 * 3:
        raise RuntimeError("invalid window dimensions")
    return hashlib.sha256(pixels).hexdigest()


def run(binary, first, verify):
    cmd = [binary.resolve()]
    if first == "icons":
        cmd.append("--icons-first")
    if verify:
        cmd.append("--hold")
    with subprocess.Popen(cmd, stdout=subprocess.PIPE, env=dict(os.environ, GPUI_AV_MEMORY="1")) as app:
        watchdog = threading.Timer(20, app.kill)
        watchdog.start()
        try:
            result = {}
            for stage in ("blank", first, "both", "stress"):
                sample = json.loads(app.stdout.readline())
                if sample["stage"] != stage or not sample["memory"]:
                    raise RuntimeError(f"invalid probe: {sample}")
                result[stage] = sample["memory"]
                if verify:
                    result[stage]["sha256"] = capture()
            if app.wait(timeout=5):
                raise RuntimeError("probe failed")
            return result
        finally:
            watchdog.cancel()
            if app.poll() is None:
                app.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["stock", "compact", "combined"]:
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    for first in ["text", "icons"]:
        for trial in range(4):
            names = ["stock", "compact", "combined"]
            if trial % 2:
                names.reverse()
            for name in names:
                row = run(getattr(args, name), first, trial == 0)
                if trial == 0:
                    hashes = [x["sha256"] for x in row.values()]
                    if len(set(hashes)) != 4:
                        raise RuntimeError("expected four distinct frames")
                    if name == "stock":
                        baseline = hashes
                    elif hashes != baseline:
                        raise RuntimeError(f"changed pixels: {name} {first} {hashes} vs {baseline}")
                print(json.dumps(dict(row, first=first, build=name, trial=trial)), flush=True)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Measure the full PlayerView example on an otherwise idle 1280x800 Xvfb."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA256 = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def cpu_seconds(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def picture():
    # Sample only the picture. An advancing clock alone cannot pass this check.
    return subprocess.check_output([
        "import", "-window", "root", "-crop", "600x300+340+200", "rgb:-"
    ])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("player", type=Path)
    parser.add_argument("x_server_pid", type=int)
    parser.add_argument("--after", type=Path, help="compare two standard builds with overlays off")
    args = parser.parse_args()
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA256:
        parser.error("Run scripts/fetch-real-clips.sh --sample")
    for second in [False, True, True, False] * (2 if args.after else 1):
        overlay = second and not args.after
        binary = args.after if second and args.after else args.player
        cmd = [binary.resolve(), CLIP] + (["--overlay"] if overlay else [])
        with subprocess.Popen(cmd) as proc:
            try:
                time.sleep(4)
                tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
                if "800x530+" not in tree or ("800x450+" in tree) != overlay:
                    raise RuntimeError(f"Unexpected window tree: {tree}")
                first = picture()
                start = time.monotonic()
                player = cpu_seconds(proc.pid)
                server = cpu_seconds(args.x_server_pid)
                time.sleep(10)
                player = cpu_seconds(proc.pid) - player
                server = cpu_seconds(args.x_server_pid) - server
                elapsed = time.monotonic() - start
                if proc.poll() is not None or first == picture():
                    raise RuntimeError("Playback did not advance")
                print(json.dumps({
                    "presenter": "overlay" if overlay else "image",
                    "build": "after" if second else "before",
                    "seconds": elapsed,
                    "cpu_percent": player * 100 / elapsed,
                    "server_percent": server * 100 / elapsed,
                    "combined_percent": (player + server) * 100 / elapsed,
                }), flush=True)
            finally:
                proc.terminate()


if __name__ == "__main__":
    main()

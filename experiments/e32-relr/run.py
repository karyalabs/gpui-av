"""Compare default and packed relocation tables on Linux."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

import psutil

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "e13-reference"))
from compare import CLIP, DIGEST


def trial(binary, mode):
    option = {"full": ["--lifecycle"], "backend": [], "audio": ["--audio"]}[mode]
    command = [binary, CLIP, *option]
    env = dict(os.environ, GPUI_AV_MEMORY="1")
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True, env=env) as child:
        try:
            time.sleep(8)
            mappings = psutil.Process(child.pid).memory_maps()
            exe = next(m for m in mappings if m.path == str(binary))
            out, _ = child.communicate(timeout=37)
        finally:
            if child.poll() is None:
                child.kill()
        if child.returncode:
            raise subprocess.CalledProcessError(child.returncode, command)
    row = json.loads(out)
    if row["backend"] != "gstreamer" or abs(row["media_seconds"] - 10) > .5:
        raise RuntimeError(row)
    if mode == "full":
        if row["presenter"] != "image" or row["blank_bar"] or row["presented"] <= 0:
            raise RuntimeError(row)
    elif row["audio"] != (mode == "audio") or row["presented"] or bool(row["unmounted"]) != (mode == "backend"):
        raise RuntimeError(row)
    return dict(binary_bytes=binary.stat().st_size, executable_pss_kib=exe.pss // 1024, **row)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("mode", choices=["full", "backend", "audio"])
    args = parser.parse_args()
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != DIGEST:
        parser.error("run scripts/fetch-real-clips.sh --sample")
    name = "pacing" if args.mode == "full" else "backend"
    for version in ["stock", "packed", "packed", "stock"] * 2:
        binary = args.root.resolve() / f"{name}-{version}"
        row = trial(binary, args.mode)
        build = "before" if version == "stock" else "after"
        print(json.dumps(dict(build=build, **row)), flush=True)

"""Compare two launch modes of the same windowless audio benchmark on Linux."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def run(binary, headless):
    env = dict(os.environ, GPUI_AV_MEMORY="1")
    if headless:
        env["ZED_HEADLESS"] = "1"
    output = subprocess.check_output([binary, CLIP, "--audio"], env=env, timeout=45)
    row = json.loads(output)
    if (row["backend"] != "gstreamer" or row["audio"] is not True
            or abs(row["media_seconds"] - 10) > .5
            or row["presented"] or row["unmounted"] or row["dropped"]):
        raise ValueError(row)
    print(json.dumps(dict(headless=headless, **row)), flush=True)


if __name__ == "__main__":
    if "ZED_HEADLESS" in os.environ or not os.environ.get("DISPLAY"):
        sys.exit("use a dedicated X server with ZED_HEADLESS unset")
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA:
        sys.exit("wrong clip")
    for mode in (False, True, True, False) * 2:
        run(Path(sys.argv[1]).resolve(), mode)

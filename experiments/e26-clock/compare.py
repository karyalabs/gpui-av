"""Compare retained audio transports in alternating fresh processes from repo root."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

clip = Path("clips/real/Big Buck Bunny.mp4")
with clip.open("rb") as stream:
    if hashlib.file_digest(stream, "sha256").hexdigest() != (
        "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"
    ):
        sys.exit("Unexpected sample digest")

before, after = map(Path, sys.argv[1:])
for build in ("before", "after", "after", "before") * 2:
    cmd = [before.resolve(), clip, "--audio"]
    if build == "after":
        cmd = [after.resolve(), clip, "--audio", "--check"]
    row = json.loads(subprocess.check_output(cmd, timeout=50))
    if row["backend"] != "gstreamer" or not row["audio"]:
        sys.exit("Expected GStreamer audio playback")
    for phase in ("visible", "partial"):
        if not row[phase]["renders"]:
            sys.exit(f"Missing timeline updates during {phase}")
    print(json.dumps(dict(build=build, **row)), flush=True)

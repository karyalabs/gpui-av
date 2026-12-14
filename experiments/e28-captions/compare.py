"""Compare the two builds using one local, captioned remux."""
import json
from pathlib import Path
import subprocess
import sys

clip, before, after = map(Path, sys.argv[1:])
for label, directory in (("before", before), ("after", after),
                         ("after", after), ("before", before)) * 2:
    for mode in ("backend", "pacing"):
        args = [(directory / mode).resolve(), clip, "--captions"]
        row = json.loads(subprocess.check_output(args, timeout=50))
        if (row["backend"] != "gstreamer" or abs(row["media_seconds"] - 10) > .5
                or row["paused_switches"] is None):
            sys.exit(f"Unexpected playback metrics {row}")
        if mode == "pacing":
            if (row["presenter"] != "image" or row["blank_bar"] or row["unmounted"]
                    or len(row["seek_picture_error_ms"]) != 20):
                sys.exit(f"Unexpected full player metrics {row}")
        elif row["audio"] or row["presented"] or not row["unmounted"]:
            sys.exit(f"Expected unmounted video {row}")
        print(json.dumps(dict(build=label, mode=mode, **row)), flush=True)

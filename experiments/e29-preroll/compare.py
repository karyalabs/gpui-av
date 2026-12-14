"""Compare full-player paused captions against the E28 cue schedule."""
import json
from pathlib import Path
import subprocess
import sys

clip, before, after = map(Path, sys.argv[1:])
for build, path in (("before", before), ("after", after),
                    ("after", after), ("before", before)) * 2:
    row = json.loads(subprocess.check_output([path.resolve(), clip, "--captions"], timeout=60))
    if (row["backend"] != "gstreamer" or row["presenter"] != "image"
            or row["blank_bar"] or row["unmounted"] or abs(row["media_seconds"] - 10) > .5):
        sys.exit("Unexpected full player metrics")
    samples = row["seek_captions"]
    if [s["seconds"] for s in samples] != [4, 12, 2, 10, 7, 1, 11, 5, 9, 3] * 2:
        sys.exit("Missing seek results")
    wrong = []
    for sample in samples:
        target = sample["seconds"]
        expected = "Orchard" if target < 6 else "Forest" if target >= 8 else None
        if sample["text"] != expected:
            wrong.append(target)
    print(json.dumps(dict(build=build, wrong=wrong, **row)), flush=True)
    if build == "after" and (wrong or any(row["seek_picture_error_ms"])):
        sys.exit("Incorrect paused seek")

"""Alternate three GPUI builds on the verified E13 film sample."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "e13-reference"))
import compare as reference


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["stock", "compact", "combined"]:
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    if reference.sha256(reference.CLIP.read_bytes()).hexdigest() != reference.DIGEST:
        parser.error("run scripts/fetch-real-clips.sh --sample")
    args.audio = False
    args.lifecycle = args.threads = args.memory = True
    for trial in range(4):
        names = ["stock", "compact", "combined"]
        if trial % 2:
            names.reverse()
        for name in names:
            args.lab = getattr(args, name)
            row = reference.gpui(args)
            if abs(row["media_seconds"] - 10) > .5 or not row["active_memory"]:
                raise RuntimeError("missing playback or page counters")
            errors = row["seek_picture_error_ms"]
            if len(errors) != 20 or any(e is None or e >= 1000 / 24 for e in errors):
                raise RuntimeError("missing or inaccurate seek picture")
            print(json.dumps(dict(row, build=name, trial=trial)), flush=True)


if __name__ == "__main__":
    main()

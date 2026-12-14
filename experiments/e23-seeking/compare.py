"""Compare paused single seeks and bursts on the verified E13 film sample."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

CLIP = Path("clips/real/Big Buck Bunny.mp4")
DIGEST = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("immediate", type=Path)
    parser.add_argument("batched", type=Path)
    args = parser.parse_args()
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != DIGEST:
        parser.error("run scripts/fetch-real-clips.sh --sample")
    for count, mode in [(6, "--seek-bursts"), (1, "--lifecycle")]:
        for variant in ["immediate", "batched", "batched", "immediate"]:
            row = json.loads(subprocess.check_output(
                [getattr(args, variant).resolve(), CLIP, mode], timeout=75))
            if row["backend"] != "gstreamer" or row["presenter"] != "image":
                raise RuntimeError("expected GStreamer through stock GPUI")
            if abs(row["media_seconds"] - 10) > .5 or not row["presented"]:
                raise RuntimeError("missing playback")
            if row["seek_count_per_update"] != count or len(row["seek_samples_ms"]) != 20:
                raise RuntimeError("incomplete seek series")
            if len(row["seek_picture_error_ms"]) != 20 or any(
                    e is None or e >= 1000 / 24 for e in row["seek_picture_error_ms"]):
                raise RuntimeError("missing or off-target picture")
            print(json.dumps(dict(row, variant=variant)), flush=True)


if __name__ == "__main__":
    main()

"""Compare CPU by Linux thread name using the E13 reference protocol."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "e13-reference"))
import compare


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stock", type=Path)
    parser.add_argument("patched", type=Path)
    args = parser.parse_args()
    if compare.sha256(compare.CLIP.read_bytes()).hexdigest() != compare.DIGEST:
        parser.error("run scripts/fetch-real-clips.sh --sample")
    args.audio = False
    args.unmounted = False
    args.display = None
    args.lifecycle = True
    args.threads = True
    args.memory = True
    args.mpv = "mpv"
    args.vo = "x11"
    args.ao = "null"
    args.hwdec = "no"
    args.software_vulkan = False
    for name in ["mpv", "stock", "patched", "patched", "stock", "mpv"] * 2:
        if name == "mpv":
            row = compare.mpv(args)
        else:
            args.lab = getattr(args, name)
            row = compare.gpui(args)
            if any(e is None or e >= 1000 / 24 for e in row["seek_picture_error_ms"]):
                raise RuntimeError("unexpected seek error")
        if abs(row["media_seconds"] - 10) > .5:
            raise RuntimeError("stalled playback")
        print(json.dumps(dict(row, build=name)), flush=True)


if __name__ == "__main__":
    main()

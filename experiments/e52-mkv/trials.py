"""Compare the same remux with automatic and constrained worker counts."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "e43-audio"))
import measure as audio

ORDER = ["before", "after", "after", "before"] * 2


def streams(path):
    return subprocess.check_output(["ffmpeg", "-v", "error", "-i", path, "-map", "0:v:0",
                                    "-map", "0:a:0", "-c", "copy", "-f", "streamhash",
                                    "-hash", "sha256", "-"])


def verify(path):
    source = audio.compare.CLIP
    if sha256(source.read_bytes()).hexdigest() != audio.compare.DIGEST:
        raise ValueError("wrong source")
    with path.open("rb") as source_file:
        magic = source_file.read(4)
    if magic != bytes.fromhex("1a45dfa3") or streams(path) != streams(source):
        raise ValueError("expected a Matroska stream copy")


def run(args):
    verify(args.clip)
    if sha256(args.before.read_bytes()).digest() == sha256(args.after.read_bytes()).digest():
        raise ValueError("identical binaries")
    audio.compare.CLIP = args.clip
    args.audio = args.memory = args.threads = False
    args.lifecycle = args.video
    args.unmounted = not args.video
    args.audio_output = args.video
    if not args.video:
        for name in ORDER:
            args.lab = getattr(args, name)
            row = audio.compare.gpui(args)
            print(json.dumps(dict(player=name, **row)), flush=True)
        return
    ref = audio.mono(subprocess.check_output(["ffmpeg", "-v", "error", "-i", args.clip,
                      "-vn", "-t", "12", "-ac", "2", "-ar", "48000", "-f", "s16le", "-"]))
    with audio.server() as service:
        for name in ORDER:
            args.lab = getattr(args, name)
            row = audio.run(args, service, audio.compare.gpui, ref)
            print(json.dumps(dict(player=name, **row)), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("clip", "before", "after"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--video", action="store_true")
    run(parser.parse_args())

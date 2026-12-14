"""Measure fresh processes reading the verified film and a padded stream copy."""
from hashlib import sha256
import json
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def pad(output):
    # Relocate the original moov to EOF and mark its previous location
    # free. Media bytes, including the extra data track, never move.
    shutil.copyfile(CLIP, output)
    with output.open("r+b") as f:
        length = f.seek(0, 2)
        f.seek(0)
        while f.tell() < length:
            start = f.tell()
            size = int.from_bytes(f.read(4), "big")
            kind = f.read(4)
            if not 8 <= size <= length - start:
                raise ValueError("expected ordinary top-level MP4 boxes")
            if kind == b"moov":
                body = f.read(size - 8)
                padding = 32 * 1024 * 1024
                f.seek(start + 4)
                f.write(b"free")
                f.seek(length)
                f.write((size + padding).to_bytes(4, "big") + b"moov")
                f.write(padding.to_bytes(4, "big") + b"free")
                f.seek(length + 8 + padding)
                f.write(body)
                return
            f.seek(start + size)
    raise ValueError("missing moov")


def measure(directory, clip, label, count):
    expected = None
    for version in ["before", "after", "after", "before"] * 2:
        binary = directory / (version + "-probe")
        output = subprocess.check_output([binary, clip, str(count)], text=True)
        read, ns, peak, info = output.strip().split(" ", 3)
        if "width: 640, height: 360" not in info or (expected and info != expected):
            raise ValueError("metadata mismatch")
        expected = info
        print(json.dumps(dict(clip=label, version=version, count=count, read=int(read),
                              ns=int(ns), peak_kib=int(peak), info=info)), flush=True)


if __name__ == "__main__":
    if sha256(CLIP.read_bytes()).hexdigest() != SHA:
        raise ValueError("wrong input")
    directory = Path(sys.argv[1]).resolve()
    if (directory / "before-probe").read_bytes() == (directory / "after-probe").read_bytes():
        raise ValueError("identical builds")
    with tempfile.TemporaryDirectory() as temp:
        padded = Path(temp) / "padded.mp4"
        pad(padded)
        measure(directory, CLIP, "original", 20000)
        measure(directory, padded, "padded", 4)

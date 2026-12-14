"""Compare both metadata readers on deterministic small MP4 box layouts."""
from pathlib import Path
from random import Random
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory


def movie(rng):
    def box(kind, body):
        if rng.choice((True, False)):
            return struct.pack(">I4sQ", 1, kind, 16 + len(body)) + body
        return struct.pack(">I4s", 8 + len(body), kind) + body

    header = rng.randbytes(78)
    color = b"nclx" + rng.randbytes(7)
    codec = rng.choice((b"avc1", b"vp09", b"hev1", b"av01"))
    visual = box(codec, header + box(b"hvcC", rng.randbytes(50)) + box(b"colr", color))
    stsd = box(b"stsd", bytes(8) + visual)
    minf = box(b"minf", box(b"stbl", stsd + box(b"stsz", rng.randbytes(1024))))
    handler = box(b"hdlr", bytes(8) + b"vide")
    audio = box(b"trak", box(b"mdia", box(b"hdlr", bytes(8) + b"soun")))
    media = box(b"mdia", rng.choice((handler + minf, minf + handler)))
    return box(b"ftyp", b"isom") + box(b"moov", audio + box(b"trak", media) + audio)


def report(directory, file, version):
    out = subprocess.check_output([directory / (version+"-probe"), file, "1"], text=True)
    return out.strip().split(" ", 3)[3]


if __name__ == "__main__":
    directory = Path(sys.argv[1]).resolve()
    rng = Random(1204)
    with TemporaryDirectory() as d:
        file = Path(d) / "case"
        for n in range(200):
            data = bytearray(movie(rng))
            if n % 2:
                i = rng.randrange(len(data))
                data[i:i+4] = rng.randbytes(4)
            file.write_bytes(data)
            before = report(directory, file, "before")
            after = report(directory, file, "after")
            if before != after or (n % 2 == 0 and before == "None"):
                raise ValueError(n, before, after)
    print("200 matched")

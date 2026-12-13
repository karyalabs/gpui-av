"""PQ transfer stress test using the host FFmpeg filters, without an HDR screen."""
import array
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

NITS = [0, 1, 10, 50, 100, 203, 400, 600, 800, 1000]
WIDTH, HEIGHT = 640, 360
COUNT = 96


def pq_code(nits):
    # SMPTE ST 2084 inverse display EOTF, limited-range 10-bit.
    p = (nits / 10000) ** (2610 / 16384)
    return round(64 + 876 * ((3424 / 4096 + 2413 / 128 * p) /
                             (1 + 2392 / 128 * p)) ** (2523 / 32))


def measure(source, output, curve):
    filters = [
        "zscale=rangein=limited:matrixin=bt2020nc:primariesin=bt2020:"
        "transferin=smpte2084:transfer=linear:primaries=bt2020:matrix=gbr:npl=100:range=full",
        "format=gbrpf32le",
        f"tonemap={curve}:peak=10:desat=0",
        "zscale=transferin=linear:primariesin=bt2020:matrixin=gbr:matrix=gbr:transfer=iec61966-2-1:primaries=bt709:range=full",
        "format=gbrp",
    ]
    proc = subprocess.Popen([
        "ffmpeg", "-v", "error", "-y", "-filter_threads", "1", "-stream_loop", "-1",
        "-f", "rawvideo", "-video_size", f"{WIDTH}x{HEIGHT}", "-pix_fmt", "yuv420p10le",
        "-i", source, "-vf", ",".join(filters), "-frames:v", str(COUNT),
        "-threads", "1", "-f", "rawvideo", output
    ])
    _, status, usage = os.wait4(proc.pid, 0)
    proc.returncode = os.waitstatus_to_exitcode(status)
    if proc.returncode:
        raise RuntimeError("FFmpeg failed")
    cpu = usage.ru_utime + usage.ru_stime
    if output.stat().st_size != WIDTH * HEIGHT * 3 * COUNT:
        raise ValueError("Missing frames")
    with output.open("rb") as f:
        pixels = f.read(WIDTH * HEIGHT * 3)
    centers = range(32, WIDTH, 64)
    codes = [pixels[x] for x in centers]
    if codes != sorted(codes) or codes[0] > 1 or codes[-1] < 240:
        raise ValueError(codes)
    for plane in [1, 2]:
        if any(abs(pixels[plane * WIDTH * HEIGHT + x] - pixels[x]) > 1 for x in centers):
            raise ValueError("Neutrality check failed")
    print(json.dumps(dict(curve=curve, cpu_ms=cpu*1000/COUNT, peak_mib=usage.ru_maxrss/1024, codes=codes)), flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "pq"
        row = [pq_code(n) for n in NITS for _ in range(WIDTH // len(NITS))]
        data = array.array("H", row * HEIGHT + [512] * (WIDTH * HEIGHT // 2))
        if sys.byteorder != "little":
            data.byteswap()
        source.write_bytes(data.tobytes())
        for mode in ["clip", "reinhard", "hable", "hable", "reinhard", "clip"] * 2:
            measure(source, Path(tmp) / "sdr", mode)

"""Run from the repository root. The single argument is the release probe binary."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA256 = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"
MODES = ["fresh", "reuse", "direct", "intermediate"]
SIZE = 640 * 360 * 4


def run(binary, work):
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA256:
        raise ValueError("Fetch the verified sample with scripts/fetch-real-clips.sh --sample")
    for fmt in ["bgra", "nv12"]:
        subprocess.run([
            "ffmpeg", "-v", "error", "-i", CLIP, "-map", "0:v:0", "-frames:v", "264",
            "-sws_flags", "neighbor+accurate_rnd", "-pix_fmt", fmt, "-f", "rawvideo", work / fmt
        ], check=True)
    reference = (work / "bgra").read_bytes()[-SIZE:]
    for offset in range(4):
        for index in [0, 1, 3, 2]:
            mode = MODES[(index + offset) % 4]
            fmt = "bgra" if mode in ("fresh", "reuse") else "nv12"
            output = work / "readback"
            result = subprocess.check_output([binary, mode, work / fmt, output], text=True)
            name, cpu, median, p95, rss, late = result.split()
            pixels = output.read_bytes()
            if name != mode or len(pixels) != SIZE or pixels[3::4] != bytes([255]) * (SIZE // 4):
                raise ValueError("Invalid output")
            error = sum(abs(a-b) for a, b in zip(reference, pixels)) / (SIZE * 0.75)
            if error > (0 if fmt == "bgra" else 2):
                raise ValueError(f"{mode} failed reference check: {error}")
            print(json.dumps(dict(mode=mode, cpu_ms=float(cpu), median_ms=float(median),
                                  p95_ms=float(p95), rss_mib=float(rss), over_budget=int(late),
                                  rgb_mae=error)), flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        run(sys.argv[1], Path(directory))

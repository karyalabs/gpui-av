"""Independent screen check for the pacing player on a dedicated 1x Xvfb."""
import json
from pathlib import Path
import runpy
import subprocess
import sys
import time

import numpy as np

HERE = Path(__file__).resolve().parent
packet = runpy.run_path(str(HERE.parent / "e35-accounting/compare.py"))
capture = runpy.run_path(str(HERE.parent / "e38-occlusion/pixels.py"))["capture"]


def references():
    packet["timestamps"]()
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", packet["CLIP"], "-frames:v", "288",
        "-vf", "scale=80:45:flags=area", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    return np.frombuffer(raw, dtype=np.uint8).reshape(288, 45, 80, 3).astype(np.float32)


def thumbnail(pixels):
    image = np.frombuffer(pixels, dtype=np.uint8).reshape(530, 800, 3)
    return image[:450].reshape(45, 10, 80, 10, 3).mean(axis=(1, 3), dtype=np.float32)


def match(ref, pictures):
    if len(pictures) != 3:
        raise ValueError("expected three screen samples")
    results = []
    for frame in pictures:
        errors = np.abs(ref - frame).mean(axis=(1, 2, 3))
        index = int(errors.argmin())
        error = float(errors[index])
        if error > 6 or index < 48:
            raise ValueError(f"unexpected picture at frame {index}, mean error {error:.2f}")
        if results and not 12 <= index - results[-1]["index"] <= 48:
            raise ValueError("screen did not advance at roughly the expected rate")
        results.append(dict(index=index, mean_rgb_error=round(error, 3)))
    return results


def probe(binary):
    ref = references()
    with subprocess.Popen([binary.resolve(), packet["CLIP"], "--controls"],
                          stdout=subprocess.PIPE, text=True) as app:
        try:
            time.sleep(5)
            pictures = []
            for i in range(3):
                if i:
                    time.sleep(1.2)
                if app.poll() is not None:
                    raise RuntimeError("player exited before capture")
                pictures.append(thumbnail(capture()))
            out, _ = app.communicate(timeout=30)
            if app.returncode:
                raise RuntimeError("player failed")
        finally:
            if app.poll() is None:
                app.kill()
    row = json.loads(out)
    result = dict(presented=row["presented"], dropped=row["dropped"])
    try:
        result["samples"] = match(ref, pictures)
    except ValueError as error:
        print(json.dumps(dict(**result, error=str(error))), flush=True)
        raise
    print(json.dumps(result))


if __name__ == "__main__":
    probe(Path(sys.argv[1]))

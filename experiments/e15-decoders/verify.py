"""Compare complete decoded streams for the verified E13 sample on Linux."""
import hashlib
import json
from pathlib import Path
import subprocess

import numpy as np

CLIP = Path("clips/real/Big Buck Bunny.mp4")
DIGEST = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def decode(*stages):
    command = ["gst-launch-1.0", "-q", "filesrc", f"location={CLIP}", "!", "qtdemux"]
    for stage in stages:
        command.extend(["!", stage])
    return command + ["!", "fdsink", "fd=1", "sync=false"]


def pictures(decoder):
    command = decode("video/x-h264", "h264parse", decoder,
                     "video/x-raw,format=I420,width=640,height=360")
    frames = []
    with subprocess.Popen(command, stdout=subprocess.PIPE) as process:
        size = 640 * 360 * 3 // 2
        while frame := process.stdout.read(size):
            if len(frame) != size:
                raise ValueError("incomplete frame")
            frames.append(hashlib.sha256(frame).digest())
        if process.wait() or not frames:
            raise RuntimeError(f"{decoder} failed")
    return frames


def audio(decoder):
    command = decode("audio/mpeg", "aacparse", decoder, "audioconvert",
                     "audio/x-raw,format=F32LE,layout=interleaved,channels=2,rate=22050")
    raw = subprocess.check_output(command)
    pcm = np.frombuffer(raw, dtype="<f4").reshape(-1, 2)
    if not len(pcm) or not np.isfinite(pcm).all() or not np.any(pcm):
        raise ValueError("invalid PCM")
    return pcm.astype(np.float64)


def alignment(a, b):
    """Positive offset means the matching signal occurs later in a."""
    radius = 2048
    offsets = []
    for second in (1, 10, 40, 56):
        start = second * 22050
        stop = start + 8192
        if min(len(a), len(b)) < stop + radius:
            return {}
        probe = b[start:stop, 0]
        if not np.any(probe):
            return {}
        search = a[start - radius:stop + radius, 0]
        offsets.append(int(np.argmax(np.correlate(search, probe, "valid"))) - radius)
    result = {"left_channel_offsets_samples": offsets}
    if len(set(offsets)) == 1:
        shift = offsets[0]
        x = a[max(shift, 0):]
        y = b[max(-shift, 0):]
        n = min(len(x), len(y))
        result["overlap_samples_per_channel"] = n
        result["aligned_rms_error"] = float(np.sqrt(np.mean((x[:n] - y[:n]) ** 2)))
    return result


def compare(before, after, a, b):
    same = sum(x == y for x, y in zip(before, after))
    result = dict(frames=[len(before), len(after)], identical_frames=same,
                  samples_per_channel=[len(a), len(b)])
    result.update(alignment(a, b))
    if a.shape == b.shape:
        diff = a - b
        rms = np.sqrt(np.mean(diff ** 2))
        result.update(peak_error=float(np.max(np.abs(diff))), rms_error=float(rms))
        if rms:
            result["signal_to_difference_db"] = float(20 * np.log10(np.sqrt(np.mean(a ** 2)) / rms))
    return result


if __name__ == "__main__":
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != DIGEST:
        raise SystemExit("Run scripts/fetch-real-clips.sh --sample")
    print(json.dumps(compare(pictures("avdec_h264"), pictures("openh264dec"),
                             audio("avdec_aac"), audio("faad")), indent=2))

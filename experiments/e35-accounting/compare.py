"""Audit full-player delivery against the verified clip's packet timestamps."""
import hashlib
import json
from pathlib import Path
import signal
import subprocess
import sys
import time

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def timestamps():
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA:
        raise ValueError("wrong clip")
    data = json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=time_base:packet=pts", "-of", "json", CLIP,
    ]))
    if data["streams"][0]["time_base"] != "1/600":
        raise ValueError("unexpected time base")
    pts = sorted(int(packet["pts"]) for packet in data["packets"])
    if len(set(pts)) != len(pts):
        raise ValueError("ambiguous timestamps")
    return {tick: index for index, tick in enumerate(pts)}


def audit(row, index):
    def picture(ns):
        tick = round(ns * 600 / 1e9)
        if abs(ns - tick * 1e9 / 600) > 1000:
            raise ValueError("picture off packet grid")
        return index[tick]

    span = picture(row["end_picture_ns"]) - picture(row["start_picture_ns"])
    if not (row["backend"] == "gstreamer" and row["presenter"] == "image"
            and row["blank_bar"] is False and row["unmounted"] == 0
            and abs(row["media_seconds"] - 10) < .5 and 228 <= span <= 252
            and row["first_picture_ms"] < 3000):
        raise ValueError("invalid playback window")
    return dict(span=span, residual=span - row["presented"] - row["dropped"])


def run(binary, stall):
    with subprocess.Popen([Path(binary).resolve(), CLIP, "--lifecycle"],
                          stdout=subprocess.PIPE, text=True) as child:
        try:
            if stall:
                time.sleep(7)
                try:
                    child.send_signal(signal.SIGSTOP)
                    time.sleep(.8)
                finally:
                    child.send_signal(signal.SIGCONT)
            output, _ = child.communicate(timeout=40)
            if child.returncode:
                raise RuntimeError(child.returncode)
            return json.loads(output)
        finally:
            if child.poll() is None:
                child.kill()


if __name__ == "__main__":
    _, before, after = sys.argv
    index = timestamps()
    failed = False
    order = ("before", "after", "after", "before")
    for stall, labels in [(False, order), (True, order), (False, order[2:] + order[:2])]:
        for label in labels:
            row = run(before if label == "before" else after, stall)
            row.update(label=label, stall_ms=800 if stall else 0)
            try:
                row.update(audit(row, index))
            finally:
                print(json.dumps(row, separators=(",", ":")), flush=True)
            if label == "after":
                failed |= abs(row["residual"]) > 1 or (stall and row["dropped"] < 12)
    if failed:
        sys.exit("check missing frames in candidate")

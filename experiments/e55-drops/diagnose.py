"""Compare a busy GPUI foreground thread with a suspended playback process."""
import json
import os
from pathlib import Path
import runpy
import sys
import subprocess
from types import SimpleNamespace
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
packet = runpy.run_path(str(HERE.parent / "e35-accounting/compare.py"))
sound = runpy.run_path(str(HERE.parent / "e43-audio/summary.py"))
STAGES = ["decoder", "orientation", "conversion", "sink", "copy", "replaced"]
ORDER = ["foreground", "process", "process", "foreground"]


def validate(row):
    counts = row["frame_drops"]
    if (set(counts) != set(STAGES) or any(type(x) is not int or x < 0 for x in counts.values())
            or sum(counts.values()) != row["dropped"]):
        raise ValueError("invalid loss attribution")
    return [counts[k] for k in STAGES]


def run(binary, index):
    sys.path.insert(0, str(HERE.parent / "e43-audio"))
    import measure
    for case in ORDER:
        if case == "process":
            row = packet["run"](binary, True)
        else:
            # The diagnostic foreground stall is limited to the sound
            # lifecycle. Use a private monitored sink for that mode.
            ref = measure.mono(subprocess.check_output([
                "ffmpeg", "-v", "error", "-i", packet["CLIP"], "-vn", "-t", "12",
                "-ac", "2", "-ar", "48000", "-f", "s16le", "-"]))
            args = SimpleNamespace(lab=binary, audio=False, audio_output=True,
                                   unmounted=False, lifecycle=True, threads=False)
            with patch.dict(os.environ, GPUI_AV_STALL_FOREGROUND="1"), measure.server() as server:
                row = measure.run(args, server, measure.compare.gpui, ref)
        print(json.dumps(dict(case=case, **row)), flush=True)
        validate(row)
        packet["audit"](row, index)


def report(folder, index):
    rows = list(map(json.loads, (folder / "stock.jsonl").read_text().splitlines()))
    if [r["player"] for r in rows] != sound["TRIALS"]:
        raise ValueError("incomplete baseline")
    for row in rows:
        sound["soundtrack"](row)
        if packet["audit"](row, index)["residual"]:
            raise ValueError("incomplete normal packet accounting")
        if "foreground_stall_ms" in row:
            raise ValueError("stall in baseline")
    controls = list(map(json.loads, (folder / "controls.jsonl").read_text().splitlines()))
    if [r["case"] for r in controls] != ORDER:
        raise ValueError("missing stress trials")
    print("case", *STAGES, "unexplained")
    for row in [r for r in rows if r["player"] == "after"] + controls:
        case = row.get("case", "normal")
        if case == "foreground":
            sound["soundtrack"](row)
            if row.get("foreground_stall_ms") != 250:
                raise ValueError("missing foreground stall")
        audit = packet["audit"](row, index)
        print(case, *validate(row), audit["residual"])


if __name__ == "__main__":
    index = packet["timestamps"]()
    if len(sys.argv) > 1 and sys.argv[1] == "run":
        run(Path(sys.argv[2]), index)
    else:
        report(Path(sys.argv[1]) if len(sys.argv) > 1 else HERE, index)

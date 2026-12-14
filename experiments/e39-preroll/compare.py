"""Run alternating stock GPUI players through seek, resume and pause cycles."""
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys

audit = runpy.run_path(str(Path(__file__).resolve().parents[1] / "e35-accounting/compare.py"))
ORDER = ("before", "after", "after", "before") * 2


def counts(stderr):
    matches = re.findall(r"(\d+) frames copied at [\d.]+ ms each; (\d+) drawn,", stderr)
    if len(matches) != 1 or "appsink-bgra format=BGRA" not in stderr:
        raise ValueError("expected one BGRA session with GStreamer copy diagnostics")
    return map(int, matches[0])


def verify(row, index):
    result = audit["audit"](row, index)
    if (len(row["resumes"]) != 20 or row["seek_picture_error_ms"] != [0] * 20
            or row["drawn"] != row["total_presented"] or row["copies"] < row["drawn"]):
        raise ValueError("inconsistent picture or seek counters")
    # QoS can also count buffers outside the displayed span across
    # transitions. Preserve the signed differences independently.
    result["resume_residuals"] = []
    for sample in row["resumes"]:
        # One video packet per picture in this fixture. Verify timestamps
        # against the same 600 Hz packet grid as the active-window audit.
        a, b = sample["start_ns"], sample["end_ns"]
        start, end = (round(ns * 600 / 1e9) for ns in (a, b))
        if (sample["presented"] < 3 or not sample["first_ms"]
                or abs(end * 1e9 / 600 - b) > 1000
                or abs(start * 1e9 / 600 - a) > 1000
                or index[end] - index[start] < sample["presented"]):
            raise ValueError(f"resume delivery mismatch {sample}")
        result["resume_residuals"].append(
            index[end] - index[start] - sample["presented"] - sample["dropped"])
    return result


if __name__ == "__main__":
    _, before, after = sys.argv
    index = audit["timestamps"]()
    for label in ORDER:
        binary = Path(before if label == "before" else after).resolve()
        proc = subprocess.run([binary, audit["CLIP"], "--resume"], timeout=60,
                              env=dict(os.environ, GPUI_AV_GSTREAMER_STATS="1",
                                       GPUI_AV_MEMORY="1"), text=True, capture_output=True)
        if proc.returncode:
            sys.exit(proc.stderr)
        row = json.loads(proc.stdout)
        row["build"] = label
        row["copies"], row["drawn"] = counts(proc.stderr)
        try:
            row.update(verify(row, index))
        finally:
            print(json.dumps(row, separators=(",", ":")), flush=True)

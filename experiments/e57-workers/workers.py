"""Compare Mesa defaults with one software raster worker in a child player."""
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
from types import SimpleNamespace
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "e43-audio"))
import measure


def snapshot(pid):
    result = {}
    for path in Path(f"/proc/{pid}/task").iterdir():
        try:
            name = (path / "comm").read_text().strip()
            if int(path.name) == pid:
                name = "foreground"
            elif name.startswith("llvmpipe-"):
                name = "llvmpipe"
            fields = list(map(int, (path / "schedstat").read_text().split()))
            result[path.name] = (name, fields)
        except FileNotFoundError:
            continue
    return result


def difference(before, after):
    result = {}
    for tid, (name, start) in before.items():
        if tid not in after or name != after[tid][0]:
            continue
        end = after[tid][1]
        if len(start) != 3 or len(end) != 3 or any(b < a for a, b in zip(start, end)):
            raise ValueError("invalid or reset schedstat counters")
        values = result.setdefault(name, [0, 0, 0, 0])
        values[0] += 1
        for i, (a, b) in enumerate(zip(start, end, strict=True)):
            values[i+1] += b - a
    return result


if __name__ == "__main__":
    if "LP_NUM_THREADS" in os.environ:
        raise ValueError("unset LP_NUM_THREADS")
    packet = runpy.run_path(str(HERE.parent / "e35-accounting/compare.py"))
    index = packet["timestamps"]()
    reference = measure.mono(subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", packet["CLIP"], "-vn", "-t", "12",
        "-ac", "2", "-ar", "48000", "-f", "s16le", "-"]))
    args = SimpleNamespace(lab=Path(sys.argv[1]), audio=False, audio_output=True,
                           unmounted=False, lifecycle=True, threads=False)
    with measure.server() as service:
        for label in ["before", "after", "after", "before"] * 2:
            env = {} if label == "before" else {"LP_NUM_THREADS": "1"}
            with patch.dict(os.environ, env):
                row = measure.run(args, service, measure.compare.gpui, reference,
                                  snapshot=snapshot)
            data = row["monitor"]
            data["scheduler"] = difference(*data.pop("snapshots"))
            print(json.dumps(dict(player=label, **row)), flush=True)
            packet["audit"](row, index)

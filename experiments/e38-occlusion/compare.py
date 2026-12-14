"""Counterbalance stock and painter by layout on the verified E35 clip."""
import json
import os
from pathlib import Path
import subprocess
import sys

from pixels import audit

MODES = ("open", "covered", "clipped")


def trials():
    # Reverse the order of layouts as well as the order within each pair.
    # Each panel is measured four times per renderer.
    for i, order in enumerate((MODES, MODES[::-1], MODES[1:] + MODES[:1],
                               (MODES[1:] + MODES[:1])[::-1])):
        for mode in order:
            for label in (("stock", "painter") if i % 2 == 0 else ("painter", "stock")):
                yield i, mode, label


def verify(row, index):
    result = audit["audit"](row, index)
    if (row["seek_presented"] != 20 or row["seek_dropped"]
            or len(row["seek_picture_error_ms"]) != 20
            or any(e is None or e >= 1000 / 24 for e in row["seek_picture_error_ms"])):
        raise ValueError("invalid paused seek series")
    return result


if __name__ == "__main__":
    _, stock, painter = sys.argv
    index = audit["timestamps"]()
    for block, mode, label in trials():
        binary = Path(stock if label == "stock" else painter).resolve()
        output = subprocess.check_output([binary, audit["CLIP"], "--occlusion", mode],
                                         env=dict(os.environ, GPUI_AV_MEMORY="1"), timeout=45)
        row = json.loads(output)
        row.update(block=block, build=label)
        try:
            if row["panel"] != mode:
                raise ValueError("wrong panel")
            row.update(verify(row, index))
        finally:
            print(json.dumps(row, separators=(",", ":")), flush=True)

#!/usr/bin/env python3
"""Run two builds of the pacing example on one verified Big Buck Bunny clip."""

import argparse
import hashlib
import json
import os
import statistics
import subprocess
from pathlib import Path

CLIP = Path("clips/real/Big Buck Bunny.mp4")
SHA256 = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--lifecycle", action="store_true", help="include startup, drift, paused seeks and release")
    modes.add_argument("--controls", action="store_true", help="measure both standard PlayerViews at 800x530")
    modes.add_argument("--isolate-controls", action="store_true",
                       help="compare an empty bar with live controls at the same size")
    modes.add_argument("--overlay", action="store_true", help="require native presentation on the second build")
    parser.add_argument("--x-server-pid", type=int, help="measure a dedicated Linux X server too")
    args = parser.parse_args()
    if args.isolate_controls and not args.before.samefile(args.after):
        parser.error("--isolate-controls needs the same pacing binary in both positions")
    env = os.environ.copy()
    if args.x_server_pid:
        env["GPUI_AV_XSERVER_PID"] = str(args.x_server_pid)
        env["GPUI_AV_CLK_TCK"] = str(os.sysconf("SC_CLK_TCK"))
    if hashlib.sha256(CLIP.read_bytes()).hexdigest() != SHA256:
        parser.error("Run scripts/fetch-real-clips.sh --sample to verify the clip")
    results = {"before": [], "after": []}
    # Alternate the starting build each pair to balance warm caches and load.
    for name in ["before", "after", "after", "before"] * 2:
        binary = getattr(args, name).resolve()
        native = args.overlay and name == "after"
        command = [binary, CLIP] + (["--overlay"] if native else [])
        if args.isolate_controls:
            command.append("--blank-bar" if name == "before" else "--controls")
        elif args.lifecycle:
            command.append("--lifecycle")
        elif args.controls:
            command.append("--controls")
        raw = subprocess.check_output(command, env=env, timeout=45)
        run = json.loads(raw)
        if run["backend"] != "gstreamer" or abs(run["media_seconds"] - 10) > 0.5:
            raise RuntimeError(f"unexpected playback: {run}")
        expected = "overlay" if native else "image"
        if (args.lifecycle or args.controls or args.overlay or args.isolate_controls) and run.get("presenter") != expected:
            raise RuntimeError(f"unexpected presenter: {run}")
        if args.isolate_controls and run.get("blank_bar") != (name == "before"):
            raise RuntimeError(f"unexpected control mode: {run}")
        if args.x_server_pid:
            if run.get("server_percent") is None:
                raise RuntimeError("missing X server CPU time")
            run["combined_percent"] = run["cpu_percent"] + run["server_percent"]
        results[name].append(run)
        print(json.dumps({"build": name, **run}), flush=True)
    for name, rows in results.items():
        medians = {
            field: statistics.median(row[field] for row in rows)
            for field, value in rows[0].items()
            if type(value) in (float, int)
            and not (args.isolate_controls and field in ("renders", "view_fps"))
        }
        print(json.dumps({"median": name, **medians}))


if __name__ == "__main__":
    main()

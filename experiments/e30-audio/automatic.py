"""Check the ordinary muted GStreamer output path for format diagnostics."""
import json
import os
from pathlib import Path
import subprocess
import sys

binary, tracks, tones = map(Path, sys.argv[1:])
failures = 0
for i in range(3):
    for test, initial, switch in (
        ("alternate_tracks_survive_a_loop", 1, 0),
        ("switch_mixed_rates", 1, 1000),
        ("switch_mixed_rates", 0, 1000),
    ):
        env = dict(os.environ, GPUI_AV_TRACK_CLIP=str(tracks.resolve()),
                   GPUI_AV_TONES=str(tones.resolve()), GPUI_AV_FIRST=str(initial),
                   GPUI_AV_SWITCH_MS=str(switch))
        env.pop("GPUI_AV_PCM_FD", None)
        env.pop("GPUI_AV_WITH_VIDEO", None)
        run = subprocess.run([binary.resolve(), test, "--ignored", "--nocapture"],
                             env=env, capture_output=True, text=True, timeout=35)
        diagnostics = run.stderr.count("CRITICAL")
        print(json.dumps(dict(trial=i+1, test=test, first=initial, switch_ms=switch,
                              exit_code=run.returncode, critical=diagnostics)), flush=True)
        if run.returncode or "1 passed" not in run.stdout or diagnostics:
            print(run.stdout + run.stderr, file=sys.stderr)
            failures += 1
if failures:
    sys.exit(f"{failures} automatic-output checks failed")

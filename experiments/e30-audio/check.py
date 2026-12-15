"""Inspect decoded tones from the isolated Linux switch_mixed_rates test."""
import array
import itertools
import json
import math
import os
from pathlib import Path
import re
import resource
import subprocess
import sys
import tempfile
import time

RATE = 44100


def tone(samples, start):
    """Require one expected frequency to account for at least 80% of the power."""
    offset = round(start * RATE)
    window = samples[offset:offset + RATE // 5]
    if len(window) != RATE // 5:
        return None
    energy = sum(x*x for x in window)
    if energy < len(window) * 100**2:
        return None
    for hz in (320, 640):
        step = 2 * math.pi * hz / RATE
        real, imag = (sum(x * f(i * step) for i, x in enumerate(window))
                      for f in (math.cos, math.sin))
        if 2 * (real**2 + imag**2) >= 0.8 * energy * len(window):
            return hz
    return None


def run(binary, clip, first, switch, video):
    with tempfile.TemporaryFile() as pcm:
        fd = pcm.fileno()
        env = dict(os.environ, GPUI_AV_TONES=str(clip.resolve()), GPUI_AV_FIRST=str(first),
                   GPUI_AV_SWITCH_MS=str(switch), GPUI_AV_PCM_FD=str(fd))
        env.pop("GPUI_AV_WITH_VIDEO", None)
        if video:
            env["GPUI_AV_WITH_VIDEO"] = "1"
        start = time.monotonic()
        test = subprocess.run([binary.resolve(), "switch_mixed_rates", "--ignored", "--nocapture"],
                              env=env, pass_fds=(fd,), capture_output=True, text=True, timeout=20)
        elapsed = time.monotonic() - start
        usage = resource.getrusage(resource.RUSAGE_CHILDREN)
        pcm.seek(0)
        samples = array.array("h", pcm.read())
    if sys.byteorder != "little":
        samples.byteswap()
    stats = re.search(r"submitted=(\d+) unmounted=(\d+) dropped=(\d+)", test.stderr)
    if test.returncode or "1 passed" not in test.stdout or not stats:
        sys.exit(test.stdout + test.stderr)
    submitted, unmounted, dropped = map(int, stats.groups())
    if submitted or bool(unmounted) != bool(video):
        sys.exit("Unexpected video output")
    selected = (320, 640)[1 - first]
    expected = [(320, 640)[first] if switch else selected, selected, selected, selected]
    actual = [tone(samples, t) for t in (.4, 1.6, 2.4, 4.4)]
    return dict(video=bool(video), first=first, switch_ms=switch,
                requested_at_ms=int(re.search(r"switch_ms=(\d+)", test.stderr)[1]),
                expected=expected, actual=actual, critical=test.stderr.count("CRITICAL"),
                pcm_seconds=len(samples)/RATE, elapsed=elapsed, unmounted=unmounted,
                dropped=dropped, cpu_percent=100*(usage.ru_utime+usage.ru_stime)/elapsed,
                peak_mib=usage.ru_maxrss/1024)


if __name__ == "__main__":
    if sys.argv[1] == "--one":
        print(json.dumps(run(Path(sys.argv[2]), Path(sys.argv[3]), *map(int, sys.argv[4:]))))
    elif sys.argv[1] == "--verify":
        binary, clip = sys.argv[2:]
        for config in itertools.product((0, 1), (0, 1000), (0, 1)):
            result = json.loads(subprocess.check_output(
                [sys.executable, __file__, "--one", binary, clip, *map(str, config)]))
            print(json.dumps(result), flush=True)
            if result["critical"] or result["expected"] != result["actual"]:
                sys.exit(f"Incorrect decoded audio or critical diagnostic for {config}")
        print("Verified 32 decoded tone windows in 8 mixed-rate switch cases")
    else:
        clip, before, after = sys.argv[1:]
        failures = 0
        for config in itertools.product((1, 0), (1000, 0), (0, 1)):
            for build in ("before", "after", "after", "before"):
                binary = before if build == "before" else after
                # Each worker has exactly one child, isolating peak RSS.
                result = json.loads(subprocess.check_output(
                    [sys.executable, __file__, "--one", binary, clip, *map(str, config)]))
                print(json.dumps(dict(build=build, **result)), flush=True)
                if build == "after" and (result["critical"] or result["expected"] != result["actual"]):
                    failures += 1
        if failures:
            sys.exit(f"{failures} candidate failures")

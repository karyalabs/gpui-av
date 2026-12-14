"""Summarize E13 process PSS by mapping group, in MiB."""
from pathlib import Path
from statistics import median
import json
import sys


def group(name):
    if name.startswith("["):
        return name
    if name.startswith("libgst"):
        return "GStreamer"
    if name.startswith(("libLLVM", "libvulkan_lvp")):
        return "LLVM + lavapipe"
    if name.startswith(("libavcodec", "libavformat", "libavutil", "libavfilter",
                        "libavdevice", "libswresample", "libswscale", "libpostproc")):
        return "FFmpeg"
    return "other libraries"


def summarize(path):
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    if rows and "headless" in rows[0]:
        for mode in (False, True):
            trials = [r for r in rows if r["headless"] is mode]
            if len(trials) != 4:
                raise ValueError("incomplete audio series")
            print("headless", mode)
            for key in ("cpu_percent", "initial_mib", "rss_mib", "playing_ms",
                        "paused_cpu_percent", "seek_ms", "after_drop_mib"):
                print(key, round(median(r[key] for r in trials), 3))
            for phase in ("active_memory", "released_memory"):
                print(phase, round(median(r[phase]["pss_kib"] for r in trials) / 1024, 2))
        return
    for player in ("mpv", "gpui"):
        trials = [r for r in rows if r.get("player") == player]
        if len(trials) != 4:
            raise ValueError(f"incomplete data for {player}")
        maps = [r["module_pss_kib"] for r in trials]
        print(path.stem, player)
        for key in sorted({group(name) for trial in maps for name in trial}):
            samples = [sum(n for name, n in trial.items() if group(name) == key)
                       for trial in maps]
            print(key, round(median(samples) / 1024, 2))
        print("mapped total", round(median(sum(m.values()) for m in maps) / 1024, 2))
        for key in ("cpu_percent", "rss_mib", "first_clock_ms", "playing_ms", "first_picture_ms",
                    "paused_cpu_percent", "seek_ms", "max_drift_ms", "end_avsync_ms"):
            if trials[0].get(key) is not None:
                print(key, round(median(r[key] for r in trials), 3))
        for phase in ("active_memory", "released_memory"):
            print(phase, round(median(r[phase]["pss_kib"] for r in trials) / 1024, 2))
        if "seek_p95_ms" in trials[0]:
            print("seek_p95_ms", round(median(r["seek_p95_ms"] for r in trials), 2))
        for key in ("presented", "unmounted", "dropped", "frame-drop-count",
                    "decoder-frame-drop-count"):
            if key in trials[0]:
                print(key, sum(r[key] for r in trials))


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        summarize(Path(arg))

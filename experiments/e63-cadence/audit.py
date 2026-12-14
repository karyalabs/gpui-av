"""Audit active native playback independently of lifecycle success on the E35 film."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import runpy

HERE = Path(__file__).resolve().parent
E35 = runpy.run_path(str(HERE.parent / "e35-accounting/compare.py"))


def packet(index, ns):
    if type(ns) is not int or ns < 0:
        raise ValueError("missing picture timestamp")
    tick = round(ns * 600 / 1_000_000_000)
    # Allow truncation to microseconds in native time conversions.
    if tick not in index or abs(ns * 600 - tick * 1_000_000_000) > 600_000:
        raise ValueError("picture outside the film's packet grid")
    return index[tick]


def audit(record, index):
    if record["sample"] != E35["SHA"]:
        raise ValueError("unexpected sample")
    m = record["metrics"]
    if (m["backend"], m["presenter"]) not in {
        ("avfoundation", "surface"), ("mediafoundation", "image"), ("gstreamer", "image")
    } or m["blank_bar"] is not False or m["unmounted"] != 0:
        raise ValueError("unexpected playback route")
    for key in ("presented", "dropped"):
        if type(m[key]) is not int or m[key] < 0:
            raise ValueError("invalid frame count")
    wall, media = m["seconds"], m["media_seconds"]
    if not all(math.isfinite(t) and t > 0 for t in (wall, media)):
        raise ValueError("invalid elapsed time")
    span = packet(index, m["end_picture_ns"]) - packet(index, m["start_picture_ns"])
    if span <= 0:
        raise ValueError("no forward picture progress")
    residual = span - m["presented"] - m["dropped"]
    timer = m.get("timer")
    wait_ms = None
    counters = {}
    if timer is not None:
        wake, wait = timer["background_ns"], timer["foreground_wait_ns"]
        if (any(type(t) is not int or t < 0 for t in (wake, wait))
                or abs(wake + wait - wall * 1e9) > 10
                or timer["guard_requested"] is not record.get("guard", False)):
            raise ValueError("invalid timer split")
        wait_ms = round(wait / 1e6, 3)
        if {"sample_ns", "dispatch_ns", "cpu_percent", "rss_mib"}.intersection(timer):
            sample, dispatch = timer["sample_ns"], timer["dispatch_ns"]
            if (any(type(t) is not int or t < 0 for t in (sample, dispatch))
                    or sample + dispatch != wait):
                raise ValueError("invalid counter sampling cost")
            cpu, rss = timer["cpu_percent"], timer["rss_mib"]
            if not (math.isfinite(cpu) and cpu >= 0 and math.isfinite(rss) and rss > 0):
                raise ValueError("invalid background process counters")
            begin, finish = timer["rss_start_ns"], timer["rss_end_ns"]
            if type(begin) is not int or type(finish) is not int or not wake <= begin <= finish:
                raise ValueError("invalid RSS sampling interval")
            counters = dict(rss_start_seconds=begin / 1e9,
                            rss_read_ms=round((finish-begin) / 1e6, 3),
                            sample_ms=round(sample / 1e6, 3),
                            dispatch_ms=round(dispatch / 1e6, 3),
                            wake_cpu_percent=cpu, sampled_rss_mib=rss,
                            wake_seconds=wake / 1e9)
    # The verified 24 fps clip has one packet every 25 ticks at 600 Hz.
    skew = span - media * 24
    issues = []
    if "error" in record or "checkpoint" in record:
        issues.append("incomplete")
    if abs(wall - 10) > 0.5 or abs(media - 10) > 0.5:
        issues.append("duration")
    if abs(skew) > 2:
        issues.append("picture_span")
    if residual:
        issues.append("accounting")
    if not m["presented"]:
        issues.append("no_submissions")
    return dict(backend=m["backend"], seconds=wall, foreground_wait_ms=wait_ms,
                intervals=span, presented=m["presented"], dropped=m["dropped"],
                residual=residual, picture_minus_media_frames=round(skew, 3), issues=issues, **counters)


def grid(verify):
    # Hosted runners do not always have ffprobe. The SHA pins this exact grid.
    if hashlib.sha256(E35["CLIP"].read_bytes()).hexdigest() != E35["SHA"]:
        raise ValueError("unexpected local sample")
    index = {25 * i: i for i in range(1440)}
    if verify and E35["timestamps"]() != index:
        raise ValueError("expected the verified 60-second 24 fps film")
    return index


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    parser.add_argument("--verify-grid", action="store_true", help="recheck all timestamps with ffprobe")
    args = parser.parse_args()
    index = grid(args.verify_grid)
    failed = False
    for file in args.files:
        count = 0
        for line, raw in enumerate(file.read_text().splitlines(), 1):
            record = json.loads(raw)
            if record.get("player") != "gpui" or record.get("mode") not in ("video", "timing"):
                continue
            count += 1
            try:
                result = audit(record, index)
            except (KeyError, TypeError, ValueError) as error:
                result = dict(issues=["invalid"], error=str(error))
            print(json.dumps(dict(file=file.name, line=line, **result)))
            failed |= bool(result["issues"])
        if not count:
            parser.error(f"no GPUI video or timing rows in {file}")
    return 3 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())

"""Exercise each native player independently. A probe cannot rank players."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import platform
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "e13-reference"))
import compare


def check_timer(row, guard):
    stamp = row.get("timer", {})
    wake, wait = stamp.get("background_ns"), stamp.get("foreground_wait_ns")
    if (stamp.get("guard_requested") is not guard
            or not all(type(t) is int and t >= 0 for t in (wake, wait))
            or abs((wake + wait) / 1e9 - row["seconds"]) > 1e-8):
        raise ValueError("missing or inconsistent timer split")
    if not 9.5 <= row["seconds"] <= 10.5:
        raise ValueError("wall time outside ten-second window")


def timing(args):
    """Independent ABBA diagnostic. Retain overruns and failed attempts."""
    if sha256(compare.CLIP.read_bytes()).hexdigest() != compare.DIGEST:
        raise ValueError("wrong sample")
    args.audio = args.unmounted = False
    binary = args.examples / ("pacing.exe" if sys.platform == "win32" else "pacing")
    failures = []
    for attempt, guard in enumerate((False, True, True, False), 1):
        record = dict(mode="timing", player="gpui", system=platform.system(),
                      machine=platform.machine(), sample=compare.DIGEST, guard=guard)
        command = [binary.resolve(), compare.CLIP, "--probe-timing"]
        if guard:
            command.append("--guard")
        try:
            row = json.loads(subprocess.check_output(command, timeout=60))
            record["metrics"] = row
            compare.validate_gpui(row, args)
            check_timer(row, guard)
            if not 9.5 <= row["media_seconds"] <= 10.5 or row["presented"] <= 0:
                raise ValueError("invalid playback interval")
        except (RuntimeError, ValueError, subprocess.SubprocessError) as error:
            record["error"] = f"{type(error).__name__}: {error}"
            failures.append(attempt)
        print(json.dumps(record), flush=True)
    return failures


def video(args, record):
    command = [args.lab.resolve(), compare.CLIP, "--probe-lifecycle"]
    try:
        child = subprocess.run(command, stdout=subprocess.PIPE, timeout=45)
        output = child.stdout
        status = child.returncode
    except subprocess.TimeoutExpired as error:
        output = error.stdout or b""
        status = "timeout"
    # Process only flushed rows. A killed process can leave a partial line.
    phases = []
    for line in output.split(b"\n")[:-1]:
        row = json.loads(line)
        phase = row.get("checkpoint")
        if phase is None:
            if status == 0 and phases == ["active", "paused", "seeked"]:
                return compare.validate_gpui(row, args)
            break
        metrics = compare.validate_gpui(row["metrics"], args)
        record.update(checkpoint=phase, metrics=metrics)
        phases.append(phase)
        if phase == "seek_timeout":
            failure = metrics["seek_failure"]
            raise RuntimeError(f"paused seek timed out at {failure['target_seconds']}s")
    raise RuntimeError(f"incomplete lifecycle (exit {status}, phases {phases})")


def fallback_audio(args):
    command = [args.lab.resolve(), compare.CLIP, "--probe-audio"]
    row = json.loads(subprocess.check_output(command, timeout=90))
    if ("open_failure" in row or row.get("backend") not in ("mediafoundation", "gstreamer")
            or row.get("audio") is not True or row.get("presented") != 0
            or row.get("unmounted") != 0):
        raise RuntimeError(f"expected Windows audio playback: {row}")
    return row


def probe(args, windows_audio=False):
    if sha256(compare.CLIP.read_bytes()).hexdigest() != compare.DIGEST:
        raise ValueError("wrong sample")
    suffix = ".exe" if sys.platform == "win32" else ""
    args.memory = args.threads = args.unmounted = args.software_vulkan = False
    args.lifecycle = args.probe_audio = True
    if windows_audio:
        if sys.platform != "win32":
            raise ValueError("the fallback probe requires Windows")
        args.ao = "wasapi"
    failures = []
    modes = ("audio",) if windows_audio else ("audio", "video")
    for mode in modes:
        args.audio = mode == "audio"
        args.lab = args.examples / (("backend" if args.audio else "pacing") + suffix)
        for run in (compare.mpv, compare.gpui):
            record = dict(mode=mode, player=run.__name__, system=platform.system(),
                          machine=platform.machine(), sample=compare.DIGEST)
            if windows_audio:
                record["route"] = "wasapi" if run is compare.mpv else "platform-with-gstreamer"
            try:
                if windows_audio and run is compare.gpui:
                    row = fallback_audio(args)
                elif run is compare.gpui and not args.audio:
                    row = video(args, record)
                    record.pop("checkpoint")
                else:
                    row = run(args)
                record["metrics"] = row
                if run is compare.gpui and not args.audio:
                    check_timer(row, False)
                if not 9.5 <= row["media_seconds"] <= 10.5:
                    raise ValueError("media time outside ten-second window")
                if not (row["rss_mib"] > 0 and row["cpu_percent"] >= 0):
                    raise ValueError("missing process measurements")
                if run is compare.gpui and (row["presented"] == 0) != args.audio:
                    raise ValueError("unexpected picture count")
            except (RuntimeError, ValueError, ConnectionError, TimeoutError, subprocess.SubprocessError) as error:
                record["error"] = f"{type(error).__name__}: {error}"
                failures.append((mode, run.__name__))
            print(json.dumps(record), flush=True)
    return failures


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--examples", type=Path, default=Path("target/release/examples"))
    parser.add_argument("--mpv", default="mpv")
    parser.add_argument("--ao", default="auto")
    parser.add_argument("--vo", default="gpu-next")
    parser.add_argument("--hwdec", default="auto-safe")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--timing", action="store_true", help="compare foreground timing with and without an activity guard")
    modes.add_argument("--windows-audio", action="store_true",
                        help="probe mpv WASAPI and platform audio after installing GStreamer")
    args = parser.parse_args()
    failures = timing(args) if args.timing else probe(args, args.windows_audio)
    if failures:
        print(f"Incomplete probe: {failures}", file=sys.stderr)
        sys.exit(3)

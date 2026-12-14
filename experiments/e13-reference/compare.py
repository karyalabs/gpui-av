"""Pair the GPUI lab with a stock mpv subprocess. Requires Python 3 and psutil."""
import argparse
from contextlib import contextmanager
import os
import sys
import threading
import json
import socket
import statistics
import subprocess
import tempfile
import time
from hashlib import sha256
from pathlib import Path

import psutil

import thread_cpu
import modules

CLIP = Path("clips/real/Big Buck Bunny.mp4")
DIGEST = "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"


class Ipc:
    def __init__(self, stream):
        self.stream = stream
        self.serial = 0
        self.restarts = 0

    def call(self, *args):
        self.serial += 1
        request = {"command": args, "request_id": self.serial}
        self.stream.write((json.dumps(request) + "\n").encode())
        self.stream.flush()
        while True:
            line = self.stream.readline()
            if not line:
                raise ConnectionError(f"mpv closed IPC during {args[0]}")
            msg = json.loads(line)
            if msg.get("event") == "playback-restart":
                self.restarts += 1
            if msg.get("request_id") == self.serial:
                if msg.get("error") != "success":
                    raise RuntimeError((args, msg))
                return msg.get("data")

    def get(self, name):
        return self.call("get_property", name)


def wait_for(condition, seconds=10):
    deadline = time.monotonic() + seconds
    while not condition():
        if time.monotonic() >= deadline:
            raise TimeoutError("mpv did not reach expected state")
        time.sleep(.01)


def cpu(proc):
    times = proc.cpu_times()
    return times.user + times.system


def rollup(text):
    """Use the same kernel counters and units as lab/examples/support/memory.rs."""
    fields = {}
    for line in text.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[2] == "kB":
            fields[parts[0]] = int(parts[1])
    return {
        "rss_kib": fields["Rss:"],
        "private_kib": fields["Private_Clean:"] + fields["Private_Dirty:"],
        "pss_kib": fields["Pss:"],
        "anonymous_pss_kib": fields.get("Pss_Anon:"),
        "file_pss_kib": fields.get("Pss_File:"),
        "shmem_pss_kib": fields.get("Pss_Shmem:"),
    }


def memory(proc):
    return rollup(Path(f"/proc/{proc.pid}/smaps_rollup").read_text())


def video_output(ipc, args):
    details = dict(vo=ipc.get("current-vo"), hwdec=ipc.get("hwdec-current"))
    if args.unmounted:
        details["decoded_size"] = [ipc.get("video-params/w"), ipc.get("video-params/h")]
        if details["decoded_size"] != [640, 360]:
            raise RuntimeError(details)
    else:
        details["window"] = [ipc.get("osd-width"), ipc.get("osd-height")]
        if details["window"] != [800, 530]:
            raise RuntimeError(details)
    if args.hwdec == "no" and details["hwdec"] != "no":
        raise RuntimeError(f"unexpected decoder: {details}")
    if details["vo"] != args.vo:
        raise RuntimeError(details)
    return details


def sample(proc, ipc, args, started):
    audio = args.audio
    wait_for(lambda: not ipc.get("idle-active") and ipc.restarts > 0)
    first = time.monotonic()
    timed_video = not audio and getattr(args, "audio_output", False)
    if timed_video:
        wait_for(lambda: (ipc.get("time-pos") or 0) >= 3)
    else:
        time.sleep(3)
    details = {"audio": audio, "ao": ipc.get("current-ao"),
               "version": ipc.get("mpv-version")}
    if args.ao != "auto" and details["ao"] != args.ao:
        raise RuntimeError(f"unexpected audio route: {details}")
    if audio:
        if ipc.get("vid") not in (False, "no"):
            raise RuntimeError("video was enabled")
    else:
        details.update(video_output(ipc, args))
    counters = [] if audio else ["frame-drop-count", "decoder-frame-drop-count"]
    before = {k: ipc.get(k) for k in counters}
    position = ipc.get("time-pos")
    if timed_video:
        details["start_picture_ns"] = round(position * 1e9)
    start_cpu = cpu(proc)
    start = time.monotonic()
    if args.threads:
        time.sleep(1)
        if getattr(args, "modules", False):
            details["module_pss_kib"] = modules.sample(proc)
        details["thread_cpu"] = thread_cpu.sample(proc.pid, args.display)
        time.sleep(max(0, 10 - (time.monotonic() - start)))
    else:
        time.sleep(10)
    elapsed = time.monotonic() - start
    used = cpu(proc) - start_cpu
    position = ipc.get("time-pos") - position
    rss = proc.memory_info().rss / 1048576
    for k in counters:
        details[k] = ipc.get(k) - before[k]
    if not audio:
        details["end_avsync_ms"] = ipc.get("avsync") * 1000
    if args.memory:
        details["active_memory"] = memory(proc)
    ipc.call("set_property", "pause", True)
    time.sleep(.25)
    idle_cpu, idle = cpu(proc), time.monotonic()
    time.sleep(2)
    idle_percent = (cpu(proc) - idle_cpu) * 100 / (time.monotonic() - idle)
    old = ipc.restarts
    seek = time.monotonic()
    ipc.call("seek", 4, "absolute+exact")
    wait_for(lambda: abs(ipc.get("time-pos") - 4) < .25 and ipc.restarts > old)
    details.update(media_seconds=position, cpu_percent=100 * used / elapsed,
                   rss_mib=rss, paused_cpu_percent=idle_percent,
                   seek_ms=1000 * (time.monotonic() - seek),
                   first_clock_ms=1000 * (first - started))
    if args.memory:
        ipc.call("stop")
        wait_for(lambda: ipc.get("idle-active"))
        time.sleep(.5)
        details["released_memory"] = memory(proc)
    return details


@contextmanager
def open_ipc(path, process):
    # mpv uses a local named pipe on Windows and a Unix socket elsewhere.
    stream = None
    sock = None
    if os.name != "nt":
        sock = socket.socket(socket.AF_UNIX)
        sock.settimeout(5)

    def connect():
        nonlocal stream
        if process.poll() is not None:
            raise RuntimeError(f"mpv exited with {process.returncode}")
        try:
            if sock is None:
                stream = open(path, "r+b", buffering=0)
            else:
                sock.connect(path)
                stream = sock.makefile("rwb")
            return True
        except (FileNotFoundError, ConnectionRefusedError):
            return False

    try:
        wait_for(connect)
        with stream:
            yield Ipc(stream)
    finally:
        if sock is not None:
            sock.close()


def mpv(args):
    with tempfile.TemporaryDirectory() as tmp:
        path = str(Path(tmp) / "ipc")
        if os.name == "nt":
            path = r"\\.\pipe\gpui-av-" + Path(tmp).name
        mute = "no" if getattr(args, "audio_output", False) else "yes"
        command = [args.mpv, "--no-config", "--no-terminal", "--mute=" + mute,
                   "--idle=yes", "--input-ipc-server=" + path]
        if args.ao != "auto":
            command.append("--ao=" + args.ao)
        if args.audio:
            command += ["--no-video", "--audio-display=no"]
        elif args.unmounted:
            command += ["--vo=null", "--hwdec=no", "--osc=no"]
        else:
            command += ["--geometry=800x530", "--no-keepaspect-window", "--osc=yes",
                        "--script-opts=osc-visibility=always", "--vo=" + args.vo,
                        "--hwdec=" + args.hwdec]
            if args.software_vulkan:
                command += ["--gpu-api=vulkan", "--gpu-context=x11vk", "--gpu-sw"]
        started = time.monotonic()
        with subprocess.Popen(command) as process:
            # Bound pipe reads as well as the ordinary playback waits.
            watchdog = threading.Timer(60, process.kill)
            watchdog.start()
            try:
                with open_ipc(path, process) as ipc:
                    ipc.call("loadfile", str(CLIP.resolve()))
                    return sample(psutil.Process(process.pid), ipc, args, started)
            finally:
                watchdog.cancel()
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()


def gpui(args):
    command = [args.lab.resolve(), CLIP]
    if args.audio:
        if getattr(args, "audio_output", False):
            command.append("--audio-output")
        else:
            command.append("--probe-audio" if getattr(args, "probe_audio", False) else "--audio")
    elif not args.unmounted:
        if getattr(args, "audio_output", False):
            command.append("--lifecycle-with-sound")
        else:
            command.append("--lifecycle" if args.lifecycle else "--controls")
    env = dict(os.environ, GPUI_AV_MEMORY="1") if getattr(args, "memory", False) else None
    if getattr(args, "threads", False):
        with subprocess.Popen(command, stdout=subprocess.PIPE, text=True, env=env) as process:
            try:
                time.sleep(4)
                if getattr(args, "modules", False):
                    mapping = modules.sample(psutil.Process(process.pid))
                profile = thread_cpu.sample(process.pid, args.display)
                output, _ = process.communicate(timeout=33)
                if process.returncode:
                    raise subprocess.CalledProcessError(process.returncode, command)
                row = json.loads(output)
                row["thread_cpu"] = profile
                if getattr(args, "modules", False):
                    row["module_pss_kib"] = mapping
            finally:
                if process.poll() is None:
                    process.kill()
    else:
        row = json.loads(subprocess.check_output(command, timeout=45, text=True, env=env))
    return validate_gpui(row, args)


def validate_gpui(row, args):
    expected = {"darwin": "avfoundation", "win32": "mediafoundation"}.get(sys.platform, "gstreamer")
    if "open_failure" in row:
        raise RuntimeError(f"audio open failed: {row}")
    if row.get("backend") != expected:
        raise RuntimeError(f"expected {expected}, got {row}")
    presenter = "surface" if expected == "avfoundation" else "image"
    if args.audio:
        if not row.get("audio"):
            raise RuntimeError("expected audio mode")
    elif args.unmounted:
        if row.get("audio") is not False or row.get("presented") != 0 or row.get("unmounted", 0) <= 0:
            raise RuntimeError(f"expected active video without a view: {row}")
    elif row.get("presenter") != presenter or row.get("blank_bar") is not False:
        raise RuntimeError(f"expected stock controls: {row}")
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lab", type=Path, help="pacing binary or backend for --audio or --unmounted")
    parser.add_argument("--mpv", default="mpv")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--audio", action="store_true")
    modes.add_argument("--unmounted", action="store_true",
                       help="compare windowless video with mpv software decode and null video output")
    parser.add_argument("--lifecycle", action="store_true", help="include startup, drift, idle, seek and teardown in GPUI video")
    parser.add_argument("--memory", action="store_true",
                        help="Linux smaps_rollup during playback and 500 ms after stop")
    parser.add_argument("--modules", action="store_true",
                        help="Linux PSS by executable and library near 4 s, enables --threads")
    parser.add_argument("--threads", action="store_true",
                        help="sample Linux thread CPU counters during eight seconds of playback")
    parser.add_argument("--display-pid", type=int,
                        help="include a dedicated display server in the Linux thread profile")
    parser.add_argument("--ao", default="auto")
    parser.add_argument("--vo")
    parser.add_argument("--hwdec")
    parser.add_argument("--software-vulkan", action="store_true")
    args = parser.parse_args()
    if args.unmounted:
        if any((args.vo, args.hwdec, args.lifecycle, args.software_vulkan, args.display_pid is not None)):
            parser.error("--unmounted sets --vo=null --hwdec=no and requires the backend example")
        args.vo, args.hwdec = "null", "no"
    else:
        args.vo, args.hwdec = args.vo or "gpu-next", args.hwdec or "auto-safe"
    if args.display_pid is not None:
        if args.display_pid <= 0 or args.audio:
            parser.error("--display-pid requires a positive PID and video")
        args.threads = True
    if args.modules:
        args.threads = True
    if args.threads and sys.platform != "linux":
        parser.error("--threads requires Linux /proc")
    if args.memory and (sys.platform != "linux" or not (args.lifecycle or args.audio or args.unmounted)):
        parser.error("--memory requires Linux with --lifecycle, --audio or --unmounted")
    if args.audio and (args.lifecycle or args.software_vulkan):
        parser.error("use --audio alone with the backend example")
    if not CLIP.exists() or sha256(CLIP.read_bytes()).hexdigest() != DIGEST:
        parser.error("run scripts/fetch-real-clips.sh --sample")
    args.display = thread_cpu.process(args.display_pid) if args.display_pid else None
    groups = {"mpv": [], "gpui": []}
    for run in [mpv, gpui, gpui, mpv] * 2:
        row = run(args)
        if abs(row["media_seconds"] - 10) > .5:
            raise RuntimeError(f"stalled playback: {row}")
        if args.memory:
            for phase in ("active_memory", "released_memory"):
                snapshot = row.get(phase)
                if not snapshot or not snapshot.get("rss_kib"):
                    raise RuntimeError(f"missing {phase} for {run.__name__}")
        groups[run.__name__].append(row)
        print(json.dumps({"player": run.__name__, **row}), flush=True)
    for name, rows in groups.items():
        medians = {key: statistics.median(row[key] for row in rows)
                   for key, value in rows[0].items() if type(value) in (int, float)}
        if args.display:
            medians["display_sample"] = {
                key: statistics.median(row["thread_cpu"]["display_sample"][key] for row in rows)
                for key in ("player_percent", "server_percent", "combined_percent")
            }
        if args.memory:
            for phase in ("active_memory", "released_memory"):
                medians[phase] = {
                    key: statistics.median(row[phase][key] for row in rows)
                    for key in rows[0][phase]
                    if all(row[phase].get(key) is not None for row in rows)
                }
        print(json.dumps({"median": name, **medians}))


if __name__ == "__main__":
    main()

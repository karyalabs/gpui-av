#!/usr/bin/env python3
"""Select routine verification from a Git diff. Run from the workspace root."""
import argparse
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import time

MAC, WIN, LINUX = "macos-latest", "windows-latest", "ubuntu-latest"
HOST = {"Darwin": MAC, "Windows": WIN, "Linux": LINUX}[platform.system()]
ALL = (MAC, WIN, LINUX)
TRANSPORT = {"video", "audio", "network", "tracks", "lifecycle"}
AV, MF, GST = "gpui-av-avfoundation", "gpui-av-mediafoundation", "gpui-av-gstreamer"
CORE, PLATFORM, REMUX = "gpui-av", "gpui-av-platform", "gpui-av-remux"
WEB, PLAYER, LAB = "gpui-av-web", "gpui-av-player", "gpui-av-lab"
PACKAGES = {AV, MF, GST, CORE, PLATFORM, REMUX, WEB, PLAYER, LAB}


def select(paths):
    packages, scripts, native = set(), set(), set()
    checks = {os_name: set() for os_name in ALL}

    def add(systems, tests=TRANSPORT):
        for system in systems:
            checks[system].update(tests)
            if system == LINUX and tests == TRANSPORT:
                checks[system].update({"decoder", "output"})

    for path in paths:
        if path.endswith(".md"):
            continue
        if path == ".github/workflows/macos.yml":
            native.add(MAC)
        if path in (".github/workflows/windows.yml", "scripts/make-clips.sh"):
            native.add(WIN)
        if path in ("scripts/serve.py", "scripts/test-serve.py"):
            scripts.add("scripts/test-serve.py")
        if path in ("scripts/prepare-gpui.py", "scripts/test-prepare-gpui.py"):
            scripts.add("scripts/test-prepare-gpui.py")
        if path in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml") or path.startswith(".cargo/"):
            packages.update(PACKAGES)
            add(ALL)
        elif path.startswith("lab/"):
            packages.add(LAB)
        elif path.startswith("crates/"):
            package = path.split("/")[1]
            if package not in PACKAGES:
                packages.add("--workspace")
                add(ALL)
                continue
            packages.add(package)
            name = Path(path).name
            if package == AV:
                if name in ("remote.rs", "loader.rs", "probe.rs", "http.rs"):
                    add([MAC], {"network"})
                elif name == "tracks.rs":
                    add([MAC], {"tracks"})
                else:
                    add([MAC])
            elif package == MF:
                add([WIN], {"network"} if name in ("http.rs", "url.rs") else TRANSPORT)
            elif package == GST:
                add([LINUX])
                if name != "x11.rs":
                    add([WIN], {"audio", "lifecycle"})
            elif package == REMUX:
                add([MAC, WIN])
                packages.add(WEB)
            elif package in (CORE, PLATFORM):
                if name == "subtitles.rs":
                    add(ALL, {"tracks"})
                else:
                    add(ALL)
        elif path in ("scripts/check-network.py", "scripts/serve.py"):
            add(ALL, {"network"})
        elif path == "scripts/make-desktop-tracks.sh":
            add(ALL, {"tracks"})
        elif path == "scripts/check-output.py":
            add([LINUX], {"output"})
        elif path in ("scripts/check-linux.sh", "experiments/e27-tracks/fixture.sh",
                      "experiments/e30-audio/check.py", "experiments/e30-audio/fixture.sh"):
            add([LINUX], {"decoder"})
        elif path in ("scripts/check-packages.sh", "scripts/desktop-smoke.rs",
                      "scripts/fetch-real-clips.sh", "LICENSE"):
            add(ALL)
        elif path == "scripts/web":
            packages.add(WEB)
    if packages & {CORE, PLATFORM, REMUX, "--workspace"}:
        native.update((MAC, WIN))
    if AV in packages:
        native.add(MAC)
    if MF in packages:
        native.add(WIN)
    return {
        "native": sorted(native),
        "packages": sorted(packages),
        "scripts": sorted(scripts),
        "matrix": [{"os": key, "checks": sorted(value)} for key, value in checks.items() if value],
    }


def git(*args):
    return subprocess.check_output(["git", *args])


def changes(base, head=None, direct=False):
    start = base if direct else git("merge-base", base, head or "HEAD").decode().strip()
    args = ["diff", "--no-renames", "--name-only", "-z", start]
    if head:
        args.append(head)
    files = git(*args, "--")
    if not head:
        files += git("ls-files", "--others", "--exclude-standard", "-z")
    return [os.fsdecode(p) for p in files.split(b"\0") if p]


def event_paths(event):
    if "pull_request" in event:
        pr = event["pull_request"]
        return changes(pr["base"]["sha"], pr["head"]["sha"])
    if event.get("before", "").strip("0"):
        return changes(event["before"], event["after"], direct=True)
    return ["Cargo.toml"]  # Manual dispatch or first push.


def run(*args, **env):
    print("+", *args, flush=True)
    subprocess.run(args, env={**os.environ, **env}, check=True)


def rust(plan, host):
    packages = set(plan["packages"])
    if host != MAC:
        packages.discard(AV)
    if host != WIN:
        packages.discard(MF)
    if packages:
        flags = ["--workspace"] if "--workspace" in packages else [
            arg for name in sorted(packages) for arg in ("-p", name)]
        targets = ["--tests"]
        if packages == {AV} and not needs_http(plan):
            targets = ["--lib"]
        run("cargo", "test", "--locked", *flags, *targets)


def needs_http(plan):
    return any(row["os"] == MAC and "network" in row["checks"] for row in plan["matrix"])


def desktop(checks):
    run("rustfmt", "--edition", "2024", "--check", "scripts/desktop-smoke.rs")
    run("bash", "scripts/check-packages.sh")
    run("bash", "scripts/fetch-real-clips.sh", "--sample")
    clip = "clips/real/Big Buck Bunny.mp4"
    binary = Path(os.getenv("CARGO_TARGET_DIR", "target")) / "debug/desktop-smoke"
    with tempfile.TemporaryDirectory() as tmp:
        voice, tracks = Path(tmp) / "voice.wav", Path(tmp) / "tracks.mp4"
        if "video" in checks:
            run(binary, "video", clip)
        if "audio" in checks or "lifecycle" in checks:
            run("ffmpeg", "-nostdin", "-v", "error", "-i", clip, "-map", "0:a:0",
                "-t", "8", "-ac", "1", "-ar", "44100", "-c:a", "pcm_s16le", voice)
        if "audio" in checks:
            run(binary, "audio", voice)
        if "tracks" in checks:
            run("bash", "scripts/make-desktop-tracks.sh", clip, tracks)
            run(binary, "tracks", tracks)
        if "network" in checks:
            run(sys.executable, "scripts/check-network.py")
        if "lifecycle" in checks:
            run(binary, "lifecycle", clip, voice, GPUI_AV_CYCLES="10")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", default="origin/main")
    parser.add_argument("--plan", action="store_true", help="only show the selected checks")
    parser.add_argument("--ci", action="store_true", help="emit GitHub Actions outputs")
    parser.add_argument("--units", action="store_true", help="skip desktop transport")
    args = parser.parse_args()
    if args.ci:
        with open(os.environ["GITHUB_EVENT_PATH"]) as stream:
            event = json.load(stream)
        paths = event_paths(event)
    else:
        paths = changes(args.base)
    plan = select(paths)
    print(json.dumps(plan, indent=2), flush=True)
    if args.plan:
        return
    if args.ci and not args.units:
        with open(os.environ["GITHUB_OUTPUT"], "a") as stream:
            plan["linux_tests"] = bool(set(plan["packages"]) - {AV, MF})
            plan["http"] = needs_http(plan)
            for key, value in plan.items():
                print(key, "=", json.dumps(value), sep="", file=stream)
        return
    run(sys.executable, "scripts/test_verify.py")
    for script in plan["scripts"]:
        run(sys.executable, script)
    if plan["packages"]:
        run("cargo", "fmt", "--all", "--check")
        if args.ci and (CORE in plan["packages"] or "--workspace" in plan["packages"]):
            run("cargo", "check", "--workspace", "--locked")
        rust(plan, HOST)
    if not args.units:
        for row in plan["matrix"]:
            if row["os"] == HOST and TRANSPORT.intersection(row["checks"]):
                desktop(row["checks"])
            if row["os"] != HOST or {"output", "decoder"}.intersection(row["checks"]):
                print("See Desktop consumer CI for additional checks on", row["os"])


if __name__ == "__main__":
    started = time.monotonic()
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
    finally:
        print(f"Verification elapsed {time.monotonic() - started:.1f}s")

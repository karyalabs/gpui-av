"""Compare the same host with immediate and on-demand GStreamer loading."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "e13-reference"))
import compare


def trial(binary, policy, mode, registry):
    env = dict(os.environ, GPUI_AV_PROBE_LOADING=policy, GPUI_AV_GSTREAMER_STATS="1",
               GST_REGISTRY=str(registry), GST_REGISTRY_1_0=str(registry))
    record = dict(policy=policy, mode=mode, registry_before=registry.exists())
    command = [binary, compare.CLIP, "--probe-" + mode]
    result = subprocess.run(command, env=env, capture_output=True, timeout=60)
    logs = result.stderr.decode(errors="replace").splitlines()
    record.update(registry_after=registry.exists(), status=result.returncode,
                  loader=[s for s in logs if "loader finished" in s])
    if result.returncode or not result.stdout.strip():
        raise RuntimeError(f"{record}, stderr tail {logs[-4:]}")
    row = json.loads(result.stdout.splitlines()[-1])
    record["metrics"] = row
    print(json.dumps(record), flush=True)
    if mode == "unused" and policy == "on-demand" and (record["loader"] or registry.exists()):
        raise RuntimeError("unused fallback initialized")
    if mode == "lifecycle":
        compare.validate_gpui(row, argparse.Namespace(audio=False, unmounted=False))
        if not 9.5 <= row["media_seconds"] <= 10.5 or row["presented"] <= 0:
            raise ValueError("playback did not cover the measurement window")
    if mode == "audio" and (row.get("open_failure") or row.get("audio") is not True):
        raise ValueError("audio unavailable")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("examples", type=Path)
    parser.add_argument("mode", choices=["unused", "lifecycle", "audio"])
    args = parser.parse_args()
    if hashlib.sha256(compare.CLIP.read_bytes()).hexdigest() != compare.DIGEST:
        parser.error("unexpected clip")
    name = "pacing" if args.mode == "lifecycle" else "backend"
    binary = args.examples.resolve() / (name + (".exe" if sys.platform == "win32" else ""))
    for policy in ("preload", "on-demand", "on-demand", "preload") * 2:
        with tempfile.TemporaryDirectory() as root:
            trial(binary, policy, args.mode, Path(root) / "registry.bin")


if __name__ == "__main__":
    main()

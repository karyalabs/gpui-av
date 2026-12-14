"""Measure a first open, same-process retry and fresh process with shared registry."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile


def run(args):
    clips = json.loads(args.manifest.read_text(encoding="utf-8"))["clips"]
    clip, = [item for item in clips if item["file"] == args.clip]
    args.out.mkdir(parents=True, exist_ok=True)
    failed = False
    with tempfile.TemporaryDirectory() as folder:
        registry = Path(folder) / "registry.bin"
        manifest = Path(folder) / "probe.json"
        env = dict(os.environ, GST_REGISTRY=str(registry), GST_REGISTRY_1_0=str(registry),
                   GPUI_AV_GSTREAMER_STATS="1")
        for labels in (("first", "retry"), ("reopen",)):
            manifest.write_text(json.dumps({"clips": [clip] * len(labels)}), encoding="utf-8")
            report = Path(folder) / f"bench-windows-vp9-{labels[0]}.json"
            print(f"{labels[0]} registry exists={registry.is_file()}", flush=True)
            try:
                proc = subprocess.run(
                    [args.lab, "--bench", manifest, "--clips", args.clips,
                     "--backend", args.backend, "--out", report],
                    env=env, timeout=90, check=False,
                )
            except subprocess.TimeoutExpired:
                print(f"{labels[0]} process timed out", flush=True)
                failed = True
                continue
            failed |= proc.returncode != 0
            if not report.is_file():
                print(f"{labels[0]} missing report, exit {proc.returncode}", flush=True)
                failed = True
                continue
            raw = report.read_bytes()
            (args.out / report.name).write_bytes(raw)
            rows = json.loads(raw)["results"]
            failed |= len(rows) != len(labels)
            for label, row in zip(labels, rows):
                print(label, json.dumps(row, separators=(",", ":")), flush=True)
                failed |= not row["pass"] or row["clip"] != args.clip
    return int(failed)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lab", type=Path)
    parser.add_argument("--manifest", type=Path, default=Path("corpus/tier-b.json"))
    parser.add_argument("--clips", type=Path, default=Path("clips-b"))
    parser.add_argument("--clip", default="vp9-opus-1280x720.webm")
    parser.add_argument("--backend", default="fallback")
    parser.add_argument("--out", type=Path, default=Path("."))
    raise SystemExit(run(parser.parse_args()))

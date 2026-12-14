#!/usr/bin/env python3
"""Prepare a private, checksum-verified GPUI renderer for an opt-in Cargo patch."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import shlex
import subprocess
import tarfile
import tempfile
import urllib.request

PACKAGE = "gpui-pre-wgpu-0.3.16"
# The registry checksum recorded in gpui-av's Cargo.lock.
SHA256 = "2a6e83b112d4349778d3e4ca71f9b6fa1f3b0751dc73e5502f0aae604377070a"
ROOT = Path(__file__).resolve().parents[1]
PATCH = ROOT / "patches" / (PACKAGE + ".patch")
EXPERIMENTS = ROOT / "experiments"
COMPACT = EXPERIMENTS / "e25-atlas/compact.patch"
SIMPLE = EXPERIMENTS / "e24-simple/simple.patch"
VARIANTS = {
    "reuse": (PATCH,),
    "compact": (COMPACT,),
    "simple": (SIMPLE,),
    "combined": (COMPACT, SIMPLE),
    "painter": (EXPERIMENTS / "e37-painter/painter.patch",),
}


def archive(offline):
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    for path in sorted((cargo / "registry/cache").glob(f"*/{PACKAGE}.crate")):
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() == SHA256:
            return data
    if offline:
        raise SystemExit(f"No verified {PACKAGE} in the Cargo cache. Run cargo fetch first.")
    url = f"https://static.crates.io/crates/gpui-pre-wgpu/{PACKAGE}.crate"
    with urllib.request.urlopen(url, timeout=30) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise SystemExit("Unexpected archive checksum. Nothing was installed.")
    return data


def prepare(destination, offline, patch=PATCH, *additional):
    if destination.exists() or destination.is_symlink():
        raise SystemExit(f"Refusing to overwrite {destination}. Choose a new directory.")
    data = archive(offline)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as temporary:
        root = Path(temporary) / PACKAGE
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as crate:
            crate.extractall(temporary, filter="data")
        # Apply in a fresh directory, including when it is inside another repository.
        subprocess.run(["git", "apply", "--no-index", "--directory", PACKAGE, patch, *additional],
                       cwd=temporary, check=True)
        config = "[patch.crates-io]\ngpui-pre-wgpu = { path = " + json.dumps(
            str(destination.resolve()), ensure_ascii=False
        ) + " }\n"
        (root / "gpui-av.toml").write_text(config, encoding="utf-8")
        root.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="new directory for the patched crate")
    parser.add_argument("--offline", action="store_true", help="only use Cargo's cache")
    parser.add_argument("--variant", choices=VARIANTS, default="reuse",
                        help="reuse textures (default), compact masks, simple shader, combined masks and shader, or scene-order drawing")
    args = parser.parse_args()
    prepare(args.destination, args.offline, *VARIANTS[args.variant])
    config = shlex.quote(str(args.destination / "gpui-av.toml"))
    print("Run from this directory to use the optional renderer:")
    print(f"  cargo --config {config} build")

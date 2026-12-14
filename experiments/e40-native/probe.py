"""Exercise each native player independently. A probe cannot rank players."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import platform
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "e13-reference"))
import compare


def probe(args):
    if sha256(compare.CLIP.read_bytes()).hexdigest() != compare.DIGEST:
        raise ValueError("wrong sample")
    suffix = ".exe" if sys.platform == "win32" else ""
    args.memory = args.threads = args.unmounted = args.software_vulkan = False
    args.lifecycle = True
    failures = []
    for mode in ("audio", "video"):
        args.audio = mode == "audio"
        args.lab = args.examples / (("backend" if args.audio else "pacing") + suffix)
        for run in (compare.mpv, compare.gpui):
            record = dict(mode=mode, player=run.__name__, system=platform.system(),
                          machine=platform.machine(), sample=compare.DIGEST)
            try:
                row = run(args)
                record["metrics"] = row
                if not 9.5 <= row["media_seconds"] <= 10.5:
                    raise ValueError("clock stalled or ran fast")
                if not (row["rss_mib"] > 0 and row["cpu_percent"] >= 0):
                    raise ValueError("missing process measurements")
                if run is compare.gpui and (row["presented"] == 0) != args.audio:
                    raise ValueError("unexpected picture count")
            except Exception as error:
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
    failures = probe(parser.parse_args())
    if failures:
        print(f"Incomplete probe: {failures}", file=sys.stderr)
        sys.exit(3)

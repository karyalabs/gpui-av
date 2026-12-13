#!/usr/bin/env bash
# Prepare isolated source trees for the E17 lab. Run from gpui-av root.
set -euo pipefail
out=${1:?supply a new output directory}
mkdir "$out"
out=$(realpath "$out")
here="$PWD/experiments/e17-lifetime"
for name in baseline automatic pool; do
    mkdir "$out/$name"
    git archive 4b37838505e23baa7d0e6306acb198ec0067045b | tar -x -C "$out/$name"
done
git -C "$out/automatic" apply --no-index "$here/automatic.patch"
# Only unpack the checksum-pinned copy of the published GPUI package.
python3 - "$out/pool" <<'PY'
import hashlib
import io
import os
from pathlib import Path
import sys
import tarfile

cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
for path in cache.glob("*/gpui-pre-0.3.16.crate"):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() == "1187be100b89c72fde97a3cff45523ea097e8bce74e798d9395f96fdda0ff01c":
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as crate:
            crate.extractall(sys.argv[1], filter="data")
        break
else:
    raise SystemExit("Missing verified GPUI 0.3.16 archive. Run cargo fetch --locked.")
PY
git -C "$out/pool" apply --no-index "$here/pool.patch"
printf '\n[patch.crates-io]\ngpui-pre = { path = "gpui-pre-0.3.16" }\n' >>"$out/pool/Cargo.toml"

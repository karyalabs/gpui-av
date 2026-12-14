#!/usr/bin/env bash
# Run from the repository root with a new directory for the test build.
set -euo pipefail
dest=${1:?new directory}
mkdir "$dest"
git archive e305233 crates lab Cargo.toml Cargo.lock rust-toolchain.toml | tar -xC "$dest"
python3 - "$dest" <<'PY'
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
git -C "$dest" apply --no-index "$PWD/experiments/e49-recycle/recycle.patch"
printf '\n[patch.crates-io]\ngpui-pre = { path = "gpui-pre-0.3.16" }\n' >>"$dest/Cargo.toml"

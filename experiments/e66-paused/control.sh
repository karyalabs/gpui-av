#!/usr/bin/env bash
set -euo pipefail
d=$(mktemp -d)
mkdir "$d/src"
git archive 307615d Cargo.toml Cargo.lock rust-toolchain.toml crates lab | tar -xC "$d/src"
cp experiments/e66-paused/empty.rs "$d/src/lab/examples/"
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
(cd "$d/src" && cargo build --release --locked -p gpui-av-lab --example empty)
for mode in none window window none none window window none; do
    "$CARGO_TARGET_DIR/release/examples/empty" "--$mode"
done

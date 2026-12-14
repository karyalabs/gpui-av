#!/usr/bin/env bash
set -euo pipefail
d=$(mktemp -d)
echo "Results in $d"
mkdir "$d/src"
git archive 307615d Cargo.toml Cargo.lock rust-toolchain.toml crates lab | tar -xC "$d/src"
cp lab/examples/{backend,pacing}.rs "$d/src/lab/examples/"
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
file=crates/gpui-av-gstreamer/src/session.rs
for v in before after; do
    if [ "$v" = after ]; then git -C "$d/src" apply --unidiff-zero "$PWD/experiments/e66-paused/paused.patch"; fi
    touch "$d/src/$file"
    (cd "$d/src" && cargo build --release --locked -p gpui-av-lab --example backend --example pacing)
    for name in backend pacing; do cp "$CARGO_TARGET_DIR/release/examples/$name" "$d/$v-$name"; done
done
export GSETTINGS_BACKEND=memory GPUI_AV_MEMORY=1 GPUI_AV_GSTREAMER_STATS=1
python3 experiments/e11-backend/compare.py "$d/before-backend" "$d/after-backend" > "$d/backend.jsonl"
python3 experiments/e43-audio/measure.py "$d/before-pacing" --video --candidate "$d/after-pacing" > "$d/warm.jsonl"
python3 experiments/e43-audio/measure.py "$d/after-pacing" --video --candidate "$d/before-pacing" > "$d/reversed.jsonl"
python3 experiments/e66-paused/report.py "$d"

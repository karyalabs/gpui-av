#!/usr/bin/env bash
# From the repo root on a Linux lab machine with virtual display and sound.
set -euo pipefail
bash scripts/fetch-real-clips.sh --sample
d=$(mktemp -d)
echo "Output directory $d"
mkdir "$d/src"
git archive 79785f07676d0083478e71fa0e885c5a42a32c10 Cargo.toml Cargo.lock rust-toolchain.toml crates lab | tar -xf - -C "$d/src"
e=experiments/e64-headers
mkdir -p "$d/src/crates/gpui-av-remux/examples"
cp "$e/probe.rs" "$d/src/crates/gpui-av-remux/examples/"
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
file=crates/gpui-av-remux/src/text.rs
for v in before after; do
    if [ "$v" = after ]; then cp "$file" "$d/src/$file"; fi
    touch "$d/src/$file"
    (cd "$d/src" && cargo build --locked --release -p gpui-av-remux --example probe &&
        cargo build --locked --release -p gpui-av-lab --example backend --example pacing)
    for n in probe backend pacing; do cp "$CARGO_TARGET_DIR/release/examples/$n" "$d/$v-$n"; done
done
python3 "$e/measure.py" "$d" > "$d/probe.jsonl"
python3 "$e/verify.py" "$d"
export GPUI_AV_GSTREAMER_STATS=1 GPUI_AV_MEMORY=1 GSETTINGS_BACKEND=memory
python3 experiments/e43-audio/measure.py "$d/before-pacing" --video --candidate "$d/after-pacing" > "$d/warm.jsonl"
python3 experiments/e11-backend/compare.py "$d/before-backend" "$d/after-backend" > "$d/backend.jsonl"
python3 experiments/e43-audio/measure.py "$d/after-pacing" --video --candidate "$d/before-pacing" > "$d/reversed.jsonl"
python3 experiments/e11-backend/compare.py "$d/after-backend" "$d/before-backend" > "$d/backend-reversed.jsonl"
python3 "$e/report.py" "$d"

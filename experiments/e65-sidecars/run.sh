#!/usr/bin/env bash
# Run from the E65 repository root on a Linux machine with E43 sound setup.
set -euo pipefail
e=experiments/e65-sidecars
d=$(mktemp -d)
echo "Results in $d"
mkdir "$d/src"
git archive 21a5660772185af314950035b52f645c94339a17 Cargo.toml Cargo.lock rust-toolchain.toml crates lab | tar -xC "$d/src"
cp "$e/lookup.rs" "$d/src/lab/examples/"
# Use the identical subtitle attachment in both full player builds.
sed -i '/player.set_muted(!with_sound, cx);/a\                    let text = std::fs::read_to_string(std::env::var_os("E65_VTT").unwrap()).unwrap();\n                    player.set_subtitles(Some(gpui_av::Subtitles::parse(\&text).unwrap()), cx);' "$d/src/lab/examples/pacing.rs"
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
file=crates/gpui-av/src/subtitles.rs
for v in before after; do
    if [ "$v" = after ]; then cp "$file" "$d/src/$file"; fi
    touch "$d/src/$file"
    (cd "$d/src" && cargo build --release --locked -p gpui-av-lab --example lookup --example pacing)
    cp "$CARGO_TARGET_DIR/release/examples/lookup" "$d/$v"
    cp "$CARGO_TARGET_DIR/release/examples/pacing" "$d/$v-pacing"
done
python3 "$e/measure.py" "$d" > "$d/results.txt"
python3 "$e/measure.py" < "$d/results.txt"
export E65_VTT="$d/nested.vtt" GSETTINGS_BACKEND=memory GPUI_AV_MEMORY=1 GPUI_AV_GSTREAMER_STATS=1
python3 experiments/e43-audio/measure.py "$d/before-pacing" --video --candidate "$d/after-pacing" > "$d/warm.jsonl"
python3 experiments/e43-audio/measure.py "$d/after-pacing" --video --candidate "$d/before-pacing" > "$d/reversed.jsonl"
python3 "$e/measure.py" --report "$d"

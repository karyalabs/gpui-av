#!/usr/bin/env bash
# Isolate the two controls in a temporary copy of the E52 source.
set -euo pipefail
d=$(mktemp -d)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
mkdir "$d/src"
git archive 92d0af6 crates lab Cargo.toml Cargo.lock rust-toolchain.toml | tar -xC "$d/src"
cd "$d/src"
f=crates/gpui-av-gstreamer/src/pipeline.rs
cp "$f" "$d/base.rs"
for mode in auto decoder convert both; do
    mkdir "$d/$mode"
    cp "$d/base.rs" "$f"
    flags=()
    if [ "$mode" != auto ]; then
        flags=(-p gpui-av-gstreamer --features gpui-av-gstreamer/mkv-workers)
    fi
    case $mode in
        decoder) sed -i 's/video_sink(serial, planar)/video_sink(false, planar)/' "$f" ;;
        convert) sed -i 's/^            if serial {$/            if false {/' "$f" ;;
    esac
    cargo build --locked --release -p gpui-av-lab "${flags[@]}" --example pacing --example backend >&2
    cp "$CARGO_TARGET_DIR"/release/examples/{pacing,backend} "$d/$mode/"
done
echo "$d"

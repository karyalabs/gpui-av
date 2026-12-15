#!/usr/bin/env bash
# Linux desktop decoder checks using the same sample as the consumer.
set -euo pipefail
cd "$(dirname "$0")/.."
export GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4"
fixtures=$(mktemp -d)
trap 'rm -rf "$fixtures"' EXIT

# Reuse the alternate audio and text tracks from the existing fixture.
export GPUI_AV_TRACK_CLIP="$fixtures/tracks.mkv"
export GPUI_AV_CAPTION_CLIP="$fixtures/captions.mkv"
TMPDIR="$fixtures" sh experiments/e27-tracks/fixture.sh >"$fixtures/track-path"
cp "$(cat "$fixtures/track-path")" "$GPUI_AV_TRACK_CLIP"
printf '1\n00:00:00,500 --> 00:00:01,500\nOrchard\n' >"$fixtures/caption.srt"
ffmpeg -nostdin -loglevel error -i "$GPUI_AV_CLIP" -i "$fixtures/caption.srt" \
    -t 8 -map 0:v:0 -map 0:a:0 -map 1:s:0 -c copy "$GPUI_AV_CAPTION_CLIP"

# The isolated mixed-rate test requires its own generated tone fixture.
export GPUI_AV_TONES GPUI_AV_FIRST=1 GPUI_AV_SWITCH_MS=1000
GPUI_AV_TONES=$(TMPDIR="$fixtures" sh experiments/e30-audio/fixture.sh)
unset GPUI_AV_PCM_FD GPUI_AV_WITH_VIDEO
# Bound the decoder process independently of compilation. A plugin can
# block in a native call where the Rust polling deadline cannot run.
host=$(rustc -vV | sed -n 's/^host: //p')
runner="CARGO_TARGET_${host^^}_RUNNER"
runner=${runner//-/_}
run_decoder() {
    env "$runner=timeout --kill-after=5s 120s" cargo test --locked "$@" --nocapture
}
run_decoder -p gpui-av-gstreamer --lib session::tests:: -- --include-ignored --test-threads=1
run_decoder -p gpui-av-gstreamer --lib soup::tests:: -- --include-ignored --test-threads=1
run_decoder -p gpui-av-player --lib audio_plays_and_seeks_without_a_window -- --ignored

# The selected index alone did not catch #89. Inspect decoded samples
# before and after the switch and across a loop using the E30 harness.
cargo test --locked -p gpui-av-gstreamer --lib --no-run --message-format=json >"$fixtures/build.jsonl"
binary=$(python3 -c 'import json, sys
print(next(r["executable"] for r in map(json.loads, sys.stdin)
           if r.get("executable") and r["target"]["name"] == "gpui_av_gstreamer"))' <"$fixtures/build.jsonl")
python3 experiments/e30-audio/check.py --verify "$binary" "$GPUI_AV_TONES"

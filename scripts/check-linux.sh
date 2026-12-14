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

cargo test --locked -p gpui-av-gstreamer --lib session::tests:: -- --include-ignored --test-threads=1
cargo test --locked -p gpui-av-gstreamer --lib soup::tests:: -- --include-ignored --test-threads=1
cargo test --locked -p gpui-av-player --lib audio_plays_and_seeks_without_a_window -- --ignored

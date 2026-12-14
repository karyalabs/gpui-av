#!/usr/bin/env bash
# Derived from the E27 fixture (Karya Labs, MIT). Use the same local
# sample on all three platforms. Keep AAC and timed text inside MP4.
set -euo pipefail
clip=${1:?provide the path to Big Buck Bunny.mp4}
out=${2:?provide the output MP4 path}
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
printf '1\n00:00:01,000 --> 00:00:05,000\nOrchard\n' >"$dir/cue.srt"
ffmpeg -nostdin -loglevel error -i "$clip" -f lavfi -i sine=frequency=640:duration=8 \
    -i "$dir/cue.srt" -t 8 -map 0:v:0 -map 0:a:0 -map 1:a -map 2:s \
    -c copy -c:a:1 aac -c:s mov_text -metadata:s:a:0 language=eng \
    -metadata:s:a:1 language=fra -metadata:s:s:0 language=eng \
    -disposition:a:0 default -disposition:a:1 0 -disposition:s:0 default \
    -movflags +faststart "$out"

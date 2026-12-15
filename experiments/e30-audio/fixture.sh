#!/bin/sh
set -eu
clip="clips/real/Big Buck Bunny.mp4"
echo "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8  $clip" | sha256sum -c - >&2
dir=$(mktemp -d)
ffmpeg -nostdin -loglevel error -i "$clip" \
    -f lavfi -i sine=frequency=320:sample_rate=22050:duration=3 \
    -f lavfi -i sine=frequency=640:sample_rate=44100:duration=3 \
    -t 3 -map 0:v:0 -map 1:a -map 2:a -c:v copy -c:a aac -ac:a:0 2 \
    -metadata:s:a:0 language=eng -metadata:s:a:1 language=fra "$dir/tones.mkv"
echo "$dir/tones.mkv"

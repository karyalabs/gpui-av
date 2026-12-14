#!/bin/sh
set -eu
clip="clips/real/Big Buck Bunny.mp4"
echo "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8  $clip" | sha256sum -c - >&2
dir=$(mktemp -d)
cat > "$dir/text.srt" <<'EOF'
1
00:00:00,500 --> 00:00:06,000
Orchard

2
00:00:07,500 --> 00:00:16,000
Forest
EOF
ffmpeg -nostdin -loglevel error -i "$clip" -i "$dir/text.srt" \
    -map 0:v:0 -map 0:a:0 -map 1:s -c copy "$dir/film.mkv"
echo "$dir/film.mkv"

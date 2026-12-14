#!/bin/sh
# Add alternate audio and two distinguishable subtitle tracks locally.
set -eu
clip="clips/real/Big Buck Bunny.mp4"
echo "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8  $clip" | sha256sum -c - >&2
dir=$(mktemp -d)
cat > "$dir/a.srt" <<'EOF'
1
00:00:00,250 --> 00:00:02,500
Orchard

2
00:00:03,000 --> 00:00:03,750
Tree
EOF
cat > "$dir/b.srt" <<'EOF'
1
00:00:01,500 --> 00:00:02,500
Verger

2
00:00:03,000 --> 00:00:03,750
Arbre
EOF
ffmpeg -nostdin -loglevel error -i "$clip" -f lavfi -i sine=frequency=640:duration=4 \
    -i "$dir/a.srt" -i "$dir/b.srt" -t 4 -map 0:v:0 -map 0:a:0 -map 1:a -map 2:s -map 3:s \
    -c copy -c:a:1 aac -metadata:s:a:0 language=eng -metadata:s:a:1 language=fra \
    -metadata:s:s:0 language=eng -metadata:s:s:1 language=fra "$dir/tracks.mkv"
echo "$dir/tracks.mkv"

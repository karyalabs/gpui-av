#!/usr/bin/env bash
# Decode once per test and feed identical samples into both conversion paths.
set -eu
dir=$(mktemp -d)
trap 'rm -f "$dir/i420" "$dir/bgra" "$dir/caps"; rmdir "$dir"' EXIT
export GPUI_AV_PLANES=$dir
clip="clips/real/Big Buck Bunny.mp4"
echo "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8  $clip" | sha256sum -c -
check() {
    local caps="$1"
    shift
    printf '%s\n' "$caps" >"$dir/caps"
    gst-launch-1.0 -q "$@" ! "$caps" ! tee name=t \
      t. ! queue ! filesink location="$dir/i420" \
      t. ! queue ! videoconvert n-threads=1 ! video/x-raw,format=BGRA ! filesink location="$dir/bgra"
    cargo test --locked -p gpui-av-gstreamer --features planar matches_videoconvert -- --ignored --nocapture
}
check 'video/x-raw,format=I420,width=640,height=360,framerate=24000/1001,colorimetry=2:4:5:4,chroma-site=dv,interlace-mode=progressive' \
    filesrc location="$clip" ! qtdemux ! h264parse ! avdec_h264 max-threads=1 ! identity eos-after=121
for color in bt601 bt709; do
    check "video/x-raw,format=I420,width=319,height=181,framerate=24/1,colorimetry=$color,interlace-mode=progressive" \
        videotestsrc num-buffers=6 pattern=smpte
done

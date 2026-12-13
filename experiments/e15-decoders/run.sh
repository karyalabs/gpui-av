#!/usr/bin/env bash
# Use only the Linux software test machine and the verified local clip.
set -euo pipefail
out=${1:?supply a new output directory}
mkdir "$out"
clip="clips/real/Big Buck Bunny.mp4"
echo "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8  $clip" | sha256sum -c -
unset GST_PLUGIN_FEATURE_RANK GPUI_AV_GSTREAMER_STATS
export E15_EXAMPLES="${CARGO_TARGET_DIR:-target}/release/examples"
for name in pacing backend; do
    cat >"$out/$name" <<'WRAPPER'
#!/usr/bin/env bash
export GST_PLUGIN_FEATURE_RANK=openh264dec:300,faad:300
exec "$E15_EXAMPLES/${0##*/}" "$@"
WRAPPER
    chmod +x "$out/$name"
done
# Verify the actual negotiated output before measuring. Refuse silent
# fallback when the plugin is installed but fails to handle this stream.
check() {
    local binary=$1 log=$2 video=$3 audio=$4
    GPUI_AV_GSTREAMER_STATS=1 "$binary" "$clip" --controls >"$log.json" 2>"$log"
    grep -F "negotiated $video " "$log"
    grep -F "negotiated $audio " "$log"
    grep -F "negotiated appsink-bgra format=BGRA" "$log"
}
check "$E15_EXAMPLES/pacing" "$out/default.log" avdec_h264 avdec_aac
check "$out/pacing" "$out/other.log" openh264dec faad
python3 experiments/e15-decoders/verify.py >"$out/quality.json"
server=()
if [[ -n ${SERVER_PID:-} ]]; then server=(--x-server-pid "$SERVER_PID"); fi
python3 experiments/e2-gstreamer/frame-pacing/compare.py "$E15_EXAMPLES/pacing" \
    "$out/pacing" --lifecycle "${server[@]}" >"$out/player.jsonl"
python3 experiments/e11-backend/compare.py "$E15_EXAMPLES/backend" \
    "$out/backend" --audio >"$out/audio.jsonl"
python3 experiments/e11-backend/compare.py "$E15_EXAMPLES/backend" \
    "$out/backend" >"$out/backend.jsonl"

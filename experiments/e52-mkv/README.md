# E52 — Small AVC attachments in Matroska

Does the worker policy for local SD H.264 in MP4 also reduce the
footprint of the same bitstreams in a Matroska file? Compare automatic
GStreamer worker counts with one libav H.264 worker and one conversion
worker. Frame threading keeps extra decoded pictures in flight. Test
CPU, memory, delivery, sound, seeks and output pixels independently.

## Method

Reuse gpui-av's EBML and track reader. If local MP4 inspection yields
no video description, inspect at most 8 KiB from the beginning. Require
a complete Tracks element before the first cluster, a single enabled
AVC video track, positive dimensions totaling at most 720 × 576 pixels
and a DefaultDuration of at least 33,333,333 ns (nominally ≤30 fps).
This is a hint from the container. The actual rate and resolution can
vary. Skip unknown or ambiguous descriptions. Audio-only sessions and
URLs bypass the file probe. Decoder selection stays with playbin.
Hardware decoders keep their own worker settings. Only the existing
MP4 path can opt into planar conversion or the shorter decoded queue.

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800,
Mesa lavapipe, GStreamer 1.26.2, Rust 1.100.1, stock GPUI 0.3.16.
No overlay, physical GPU, HDR screen or sound device. Base 93c468f
using E51 binaries (only results changed since that build). Remux the
SHA-256 verified 640×360 sample with FFmpeg 7.1.5, preserving packet
payloads. Both H.264 and AAC stream hashes must match the MP4.
The Matroska clock uses milliseconds, so audit each submitted range
against actual MKV packet timestamps. Compare only within this series.

Use two ABBA blocks of fresh processes per series. Repeat the visible series. The
[backend](backend.jsonl) plays muted video without a mounted view.
Unmounted replacements describe decode progress, not screen delivery.
The [full player](video.jsonl) uses an 800×530 window with live controls,
an 800×450 picture and unmuted audio through the [E43](../e43-audio/)
virtual sound server. See [E44](../e44-sound/) for setup and timing.
After three seconds of warmup sample ten seconds active, two paused,
then one backend or twenty player seeks. CPU is process time in percent
of one core. RSS samples are near playback end and 500 ms after drop.

## Reproduce

Use the E43 setup plus xwininfo and ImageMagick on an isolated display.

```bash
set -eu
# Fetch the experimental commit if the local clone only has squashed main.
git cat-file -e 92d0af6^{commit} 2>/dev/null || git fetch origin refs/pull/118/head
bash scripts/fetch-real-clips.sh --sample
d=$(mktemp -d)
mkdir "$d/base" "$d/before" "$d/after"
git archive 93c468f | tar -xC "$d/base"
mkdir "$d/candidate"
git archive 92d0af6 | tar -xC "$d/candidate"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export CARGO_TARGET_DIR="$PWD/target" GSETTINGS_BACKEND=memory
(cd "$d/base" && cargo build --release --locked -p gpui-av-lab --example backend --example pacing)
cp target/release/examples/{backend,pacing} "$d/before/"
cargo build --release --locked --manifest-path "$d/candidate/Cargo.toml" -p gpui-av-lab -p gpui-av-gstreamer \
  --features gpui-av-gstreamer/mkv-workers --example backend --example pacing
cp target/release/examples/{backend,pacing} "$d/after/"
ffmpeg -v error -i 'clips/real/Big Buck Bunny.mp4' -map 0:v:0 -map 0:a:0 \
  -c copy -avoid_negative_ts disabled "$d/sample.mkv"
e=experiments/e52-mkv
export GPUI_AV_GSTREAMER_STATS=1
python3 "$e/trials.py" "$d/sample.mkv" "$d/before/backend" "$d/after/backend" > "$d/backend.jsonl"
python3 "$e/trials.py" "$d/sample.mkv" "$d/before/pacing" "$d/after/pacing" --video > "$d/video.jsonl"
python3 "$e/trials.py" "$d/sample.mkv" "$d/before/pacing" "$d/after/pacing" --video > "$d/repeat.jsonl"
python3 "$e/report.py" "$d/sample.mkv" "$d"
python3 "$e/pixels.py" "$d/sample.mkv" "$d/before/pacing" "$d/after/pacing"
python3 -m unittest discover -s "$e"
```

## Attribution

This extends the existing gpui-av [Matroska parser](../../crates/gpui-av-remux/src/matroska.rs)
and [MP4 decoder policy](../../crates/gpui-av-gstreamer/src/pipeline.rs)
(MIT). See the Matroska team's [element definitions](https://www.matroska.org/technical/elements.html)
for DefaultDuration and PixelWidth/Height. Credit the GStreamer
developers for [playbin element setup](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c)
and [gst-libav worker control](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-libav/ext/libav/gstavviddec.c).
See [E15](../e15-decoders/) for the LGPL-2.0-or-later license checks
and copyright notices. The [FFmpeg developers' tools](https://ffmpeg.org/legal.html)
are external. [Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender
Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No third-party implementation, codecs or media bundled.

## Backend results

Medians across four pairs. The final column takes the median of
within-pair differences. Playback advanced through 960 unmounted
replacements per build without a reported drop.

| Metric | Before | After | Paired change |
| --- | ---: | ---: | ---: |
| Active CPU % | 6.45 | 5.20 | −1.57 |
| Active RSS MiB | 73.87 | 65.98 | −7.86 |
| Paused CPU % | 0.169 | 0.158 | −0.018 |
| Playing ms | 157.71 | 159.32 | +2.86 |
| Seek ms | 31.33 | 28.51 | −2.88 |
| Released RSS MiB | 75.44 | 68.26 | −7.24 |

Active CPU fell in three pairs and active and released RSS fell in
all four. The muted audio fallback can affect timing. Use the visible
runs for sound and submission checks.

## Functional checks

The [E38 comparison](pixels.txt) matched all six candidate windows
against the baseline with captions on and off at four seconds in
open, covered and clipped modes. The E52 low-memory prototype reproduced
the same hashes. The initial [E27 tests](track.jsonl) passed in both
builds before gating. After gating, one default run completed both Rust
tests with no reported drops but **failed** the diagnostic check with
148 GStreamer-Audio-CRITICAL messages about GstAudioInfo and GstAudioMeta
during audio-only playback. This path skips the video probe. Both
[retries](track-final.jsonl) passed without criticals. This intermittent
issue predates E52, see [PR 89](https://github.com/karyalabs/gpui-av/pull/89).
A correct track index cannot establish that the selected sound played.
Follow [E27](../e27-tracks/#reproduce) for the alternate audio,
subtitle, loop and audio-only fixtures. Their debug process timings
are separate from the release measurements.

## Visible results

The [initial series](video.jsonl) had one additional drop in the
candidate, so we ran [a repeat](repeat.jsonl). In its first pair the
candidate submitted 237 frames and reported two drops across 238
packet intervals. The last observed timestamp was 12.917 seconds.
This could include a late drop past the final submitted picture.
The cause is unconfirmed. Preserve that pair in the raw data and
exclude both rows from matched comparisons. Its baseline reported
eight drops. All other intervals reconciled exactly.

Medians except frame totals. Each cell shows automatic → limited.

| Metric | Initial 4 pairs | Repeat 3 pairs | All 7 matched |
| --- | ---: | ---: | ---: |
| CPU % | 35.25 → 35.37 | 36.42 → 38.59 | 35.62 → 36.36 |
| RSS MiB | 175.42 → 166.82 | 176.16 → 167.20 | 175.68 → 166.91 |
| First picture ms | 405 → 441 | 490 → 465 | 458 → 443 |
| Paused CPU % | 0.416 → 0.422 | 0.589 → 0.545 | 0.522 → 0.442 |
| Seek p95 ms | 57.85 → 63.60 | 48.05 → 92.50 | 52.04 → 63.85 |
| Peak picture clock difference ms | 49.67 → 31.02 | 55.97 → 56.77 | 55.90 → 37.28 |
| Released RSS MiB | 166.86 → 161.00 | 167.13 → 162.74 | 167.13 → 161.70 |
| Submitted | 955 → 954 | 717 → 713 | 1672 → 1667 |
| Reported drops | 5 → 6 | 4 → 7 | 9 → 13 |

All 280 matched seeks hit the requested timestamp. The captured
soundtrack offset changed by at most one sample. No physical A/V sync
claim. Active and released RSS fell in all seven pairs. Median paired
savings were 8.62 and 5.05 MiB, respectively. CPU rose in four pairs
and seek p95 rose in five. Keep automatic scheduling by default.

The comparison isolated the worker change before feature gating.
At 92d0af6 it was available directly with `gpui-av-gstreamer/mkv-workers` or through
the experimental `gstreamer-low-memory` feature on the platform and
player crates. The latter also enables MP4-specific options. [E53](../e53-workers/) tested
the stages independently and retained only the decoder limit for MKV.

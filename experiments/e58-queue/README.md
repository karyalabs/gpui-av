# E58 — Short decoded queues with monitored sound

[E20](../e20-memory/) reduced decoded read-ahead for local SD AVC
files with a stock GPUI image presenter. That experiment was muted.
[E41](../e41-combined/) paired the shorter queue with late conversion.
Does the queue alone still help with the current BGRA image path,
real timestamp accounting and sound?

## Setup

Stock 21bfc3e against the same build with only the short-queue
feature. The queue blocks upstream at one decoded buffer instead
of three on eligible local MP4s (I420 system memory at up to 30 fps
and up to 720×576 pixels in area). No leaky queue, overlay, GPUI
patch, renderer tuning or late conversion. Both builds use the same
appsink deadlines and the same file.

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb
1280×800 at 1×, Mesa lavapipe defaults, Rust 1.100.1, GPUI 0.3.16,
GStreamer 1.26.2. Verified 640×360 H.264/AAC MP4 at 24 fps.
No physical hardware GPU, sound output or display measurements.

Use [E43](../e43-audio/) for sound setup and [E45](../e45-sampling/)
for paired video, audio and clock checks. Full 800×530 player with
visible controls, three seconds warmup, ten active, two paused and
twenty paused seeks per run. Two ABBA ABBA series with fresh players.
Separately, [E11](../e11-backend/) measures the windowless backend
with muted audio and one seek per run. Unmounted pictures are expected.
Report CPU as percent of one core. RSS counts all resident pages.
PSS divides shared pages among processes. Sample both at the end of
active playback and 500 ms after release. See [E20](../e20-memory/)
for definitions and teardown caveats.

## Reproduce

```bash
set -eu
bash scripts/fetch-real-clips.sh --sample
d=$(mktemp -d)
mkdir "$d/src"
git archive 21bfc3e crates lab Cargo.toml Cargo.lock rust-toolchain.toml | tar -xC "$d/src"
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export GPUI_AV_MEMORY=1 GSETTINGS_BACKEND=memory
unset LP_NUM_THREADS
for variant in stock short; do
    flags=()
    if [ "$variant" = short ]; then
        flags=(-p gpui-av-gstreamer --features gpui-av-gstreamer/short-queue)
    fi
    (cd "$d/src" && cargo build --locked --release -p gpui-av-lab "${flags[@]}" --example backend --example pacing)
    cp target/release/examples/pacing "$d/$variant"
    cp target/release/examples/backend "$d/$variant-backend"
done
for name in first repeat; do
    GPUI_AV_GSTREAMER_STATS=1 python3 experiments/e43-audio/measure.py "$d/stock" --video --candidate "$d/short" > "$d/$name.jsonl" 2> "$d/$name.log"
    grep 'decoded video queue' "$d/$name.log"
done
python3 experiments/e11-backend/compare.py "$d/stock-backend" "$d/short-backend" > "$d/backend.jsonl"
python3 experiments/e58-queue/report.py "$d"
```

## Results

Medians except counts. The [windowless](backend.jsonl) comparison
uses four pairs. [First](first.jsonl) and [repeat](repeat.jsonl)
full-player comparisons pooled eight pairs. Both compare E20's
existing feature against the ordinary policy, before adding the
per-source switch. Each short-queue run with controls logged the
3 → 1 change. All sixteen visible runs negotiated BGRA at appsink.

| Metric | Backend ordinary → short | Player ordinary → short |
| --- | ---: | ---: |
| Active CPU % | 6.06 → 4.72 | 34.34 → 34.83 |
| RSS MiB | 66.18 → 64.53 | 167.04 → 165.61 |
| PSS MiB | 64.57 → 63.01 | 155.59 → 154.14 |
| Playing or first picture ms | 175 → 151 | 488 → 414 |
| Paused CPU % | 0.153 → 0.209 | 0.571 → 0.449 |
| One seek or p95 of 20 seeks ms | 28.67 → 36.49 | 71.30 → 66.79 |
| Peak picture clock difference ms | — | 61.89 → 40.01 |
| Released RSS MiB | 68.37 → 66.79 | 162.12 → 161.07 |
| Released PSS MiB | 66.83 → 65.32 | 151.11 → 149.37 |
| Unmounted replacements | 958 → 960 | 0 → 0 |
| Submitted pictures | 0 → 0 | 1905/1920 → 1913/1919 |
| Reported drops | 2 → 0 | 15 → 6 |

All visible intervals reconciled with source packet timestamps. Thirteen
ordinary losses were pending replacements and two were orientation QoS
reports. All six losses with shorter buffering were replacements. All
320 measured seeks showed the requested picture. Monitored sound offset
changed by at most one sample. These are submission and virtual sink
measurements. Physical sync remains unverified.

The within-pair median active RSS saving was 1.56 MiB with controls.
Active RSS and PSS fell in seven of eight pairs, released RSS in all
eight. Active CPU rose in five pairs, with a median increase of 0.77
percentage points. The shorter queue also took longer to seek in the
windowless series. Prefer an explicit memory hint over a default change.

On Linux, `Source::file(path).prefer_low_memory()` requests the same
queue for eligible MP4s without enabling late conversion. For eligible
MKVs it selects [E53's decoder policy](../e53-workers/) instead.
The caller can choose per file in a standard build. Existing Cargo
features still apply to the whole build.

## Integration checks

With a standard debug build of the player example, start the sample
once normally and once with `--low-memory` after the file path. With
`GPUI_AV_GSTREAMER_STATS=1` only the latter logged the queue change.
Both reached the BGRA sink. The timing rows above use release builds.

For the separate media checks, stream-copy the E27 track fixture
and E11 caption fixture to MP4 using `ffmpeg -i input.mkv -map 0 -c copy
-c:s mov_text output.mp4` so the MP4 policy applies. Set the track
and caption environment variables to those files, and `GPUI_AV_CLIP`
to the original sample. With a private PulseAudio sink, the following
passed twelve tests including looping, track changes, captions, seeking,
audio-only, authenticated playback and caps selection.

```bash
GPUI_AV_GSTREAMER_STATS=1 cargo test --workspace --lib --features gpui-av-gstreamer/short-queue -- --ignored --nocapture --test-threads=1 --skip text::tests::reads_ffmpeg --skip x11::
```

## Attribution

Extends gpui-av's own [E20](../e20-memory/) with [E55](../e55-drops/#attribution)
loss accounting. Credit the GStreamer developers for
[queue](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/plugins/elements/gstqueue.c)
and [playbin](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c)
(LGPL-2.0-or-later). See [E43](../e43-audio/#credits-and-licenses)
for sound verification. [Big Buck Bunny](https://www.bigbuckbunny.org/)
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No external code or media bundled.

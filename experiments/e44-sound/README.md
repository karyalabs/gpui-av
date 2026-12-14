# E44 — What does a visible player cost while delivering sound?

Measure the full stock player with live controls against mpv with the
on-screen controller visible. Then compare the same stock player with
[E41](../e41-combined/)'s optional short queue and late conversion.
Use the [E43](../e43-audio/) private PulseAudio monitor to check the
music in both players. Use the [E35](../e35-accounting/) packet audit
to distinguish source frame intervals from GPUI image submissions.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1×, Mesa lavapipe software Vulkan. Rust 1.100.1, GPUI 0.3.16,
GStreamer 1.26.2, mpv 0.40.0 x11 software decode. No GPUI patch or
overlay. Same verified 640×360 H.264/AAC [Big Buck Bunny](https://www.bigbuckbunny.org/)
sample © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Both windows measure 800×530 with an 800×450 picture. Player interfaces
differ. No physical GPU, sound card or HDR display.

Use the dependencies and isolated host from E43. The new lab option
enables sound explicitly. Keep it inside the private test server if
you do not intend to play audio on your desktop.

```sh
set -eu
bash scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
d=$(mktemp -d)
cargo build --release --locked -p gpui-av-lab --example pacing
cp target/release/examples/pacing "$d/stock"
cargo build --release --locked -p gpui-av-lab -p gpui-av-gstreamer \
  --features gpui-av-gstreamer/short-queue,gpui-av-gstreamer/planar --example pacing
cp target/release/examples/pacing "$d/low"
python3 experiments/e43-audio/measure.py "$d/stock" --video > "$d/reference.jsonl"
python3 experiments/e43-audio/measure.py "$d/stock" --video --candidate "$d/low" > "$d/variant.jsonl"
python3 -m unittest discover experiments/e44-sound
python3 experiments/e44-sound/report.py "$d/reference.jsonl" "$d/variant.jsonl"
```

## Why align by media time?

In a discarded pilot, waiting three seconds after the first submission
started two GPUI samples at 1.58 and 1.54 seconds in the picture stream.
The initial image can sit on screen while the audio clock starts.
For this experiment wait for the submitted picture timestamp or mpv
time-pos to reach three seconds. Reject starts two frame intervals
or more past the target. The usual muted and audio-only modes retain
their old warmup. The JSON audio flag means audio-only mode, so false
is expected here.

Four alternating pairs per series, ten seconds of active wall time
per player. Measure player CPU relative to one core, excluding Xvfb.
Sample resident memory in MiB at the end of the active interval.
Measure pause over two seconds and GPUI RSS again 500 ms after release.
The monitor measures player plus server CPU separately from four to
twelve seconds after launch. This window can include warmup. The
recorder runs in another process. See E43 for sample matching and
[credits and license checks](../e43-audio/#credits-and-licenses) and
[E13](../e13-reference/#attribution-and-verification) for mpv and
psutil. All dependencies installed separately. No copied code or media.

## [Reference series](reference.jsonl)

| Median or total count | mpv x11 | gpui-av default |
| --- | ---: | ---: |
| Active CPU | 19.30% | 31.41% |
| Active RSS | 80.71 | 168.35 |
| Player + sound server CPU, eight seconds | 21.69% | 32.31% |
| Paused CPU | 0.00% | 0.56% |
| Startup event, ms | 269 | 429 |
| Reported drops | 2 renderer, 0 decoder | 2 |

Both routes delivered the expected soundtrack through the same
virtual sink. The correlations exceeded 0.998 with zero change in
offset across five seconds. GPUI submitted 958 of 960 pictures,
with zero unexplained intervals. Two of four GPUI runs exceeded 30%.
mpv reported two losses in its first run. Its drop counters do not
independently verify the number of pictures displayed.

GPUI reached all 80 paused seek targets with exact picture timestamps.
The median of the four p95 values was 55.83 ms. Median peak picture
timestamp difference from the playback clock was 37.43 ms. After
release the process retained 163.48 MiB RSS. mpv reported 40.43 ms
to restart after one seek per run and 0.13 ms end-of-window A/V offset.
These measure different events. Startup also differs, from launch to
playback restart for mpv and from window creation to the first picture
submission for GPUI. Neither establishes speaker-to-screen timing.

## [Optional low-memory series](variant.jsonl)

| Median or total count | Default | Short queue + planar |
| --- | ---: | ---: |
| Active CPU | 33.87% | 33.43% |
| Active RSS | 167.90 | 166.60 |
| Player + sound server CPU, eight seconds | 35.37% | 33.37% |
| Paused CPU | 0.40% | 0.48% |
| First picture, ms | 411 | 455 |
| Seek p95, ms | 56.14 | 54.52 |
| Peak picture clock difference, ms | 33.99 | 41.60 |
| Released RSS | 163.34 | 163.11 |
| Submitted / expected | 959 / 960 | 956 / 960 |
| Reported drops | 1 | 4 |

Both builds matched the audio with correlations above 0.998 and zero
sample change. All 160 seek timestamps matched, with no unexplained
playback intervals. RSS fell in all four pairs, with a median paired
change of −1.13 MiB. CPU fell in two pairs and rose in two. Despite
the lower group median, the median of the paired changes was +1.07
percentage points. Three runs per build exceeded 30%. Keep this
combination optional given the additional drops and mixed CPU results.
Use the concurrent control in each series. The variation between
default runs is much larger than the difference in median CPU.

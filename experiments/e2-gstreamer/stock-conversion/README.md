# E2 — video conversion on stock GPUI

## Question

Can the full player get below 30% of one core and reduce resident
memory while keeping up with a 24 fps clip on the standard image path?

## Setup

Compare `f5f636c` with this change, using crates.io `gpui-pre` 0.3.16,
wgpu 30.0.2, Rust 1.100.1 and GStreamer 1.26.2 on Debian 13, Xeon
Platinum 8573C, four-core quota, 16 GiB limit. The host uses software
Vulkan (Mesa lavapipe) and a dedicated Xvfb display. There is no
physical GPU or audio device.

Both builds play the same muted, SHA-256 verified 640×360 H.264/AAC
excerpt of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Each uses
the 800×530 PlayerView with live controls, an 800×450 picture and
the GPUI image presenter. No overlay or GPUI patches. Each series
runs eight fresh processes in AB, BA, AB, BA order. Each process
warms up for three seconds then plays for ten measured seconds.

The first series uses Mesa defaults. The second sets `LP_NUM_THREADS=1`
for **both** executables to measure sensitivity to the software
renderer worker count. This is a diagnostic. The library leaves the
host process's renderer settings alone.

## Reproduce

Run on an otherwise idle display after both builds have finished.

```sh
scripts/fetch-real-clips.sh --sample
old=$(mktemp -d)
git archive f5f636c | tar -x -C "$old"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
(cd "$old" && cargo build --locked --release --target-dir target -p gpui-av-lab --example pacing)
cargo build --locked --release --target-dir target -p gpui-av-lab --example pacing
export DISPLAY=:97
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp &
server=$!
trap 'kill "$server"' EXIT
sleep 1
driver=experiments/e2-gstreamer/frame-pacing/compare.py
binary=target/release/examples/pacing
unset LP_NUM_THREADS
python3 "$driver" "$old/$binary" "$binary" --controls --x-server-pid "$server"
LP_NUM_THREADS=1 python3 "$driver" "$old/$binary" "$binary" --controls --x-server-pid "$server"
```

## Results

Medians of four runs per build. CPU is process time relative to one
logical core. The last column includes Xvfb CPU added per run. RSS
is resident memory at the end of each sample. FPS counts distinct
pictures submitted to GPUI. Drops count replaced and late pictures
during the sample. These counters cannot verify physical scanout.

| Mesa | Build | CPU % | RSS MiB | Video fps | Drops | CPU with Xvfb % |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [Default](default.jsonl) | before | 37.36 | 188.87 | 23.95 | 0.5 | 40.31 |
| [Default](default.jsonl) | after | 36.38 | 189.09 | 23.95 | 0.5 | 38.98 |
| [One worker](one-worker.jsonl) | before | 33.48 | 190.04 | 23.90 | 1 | 36.53 |
| [One worker](one-worker.jsonl) | after | 33.64 | 188.88 | 23.90 | 1 | 37.19 |

The default CPU median fell by 0.98 percentage points. Individual runs
overlap (34.6–41.3% before, 34.1–41.8% after), and the second series
shows no CPU gain. Frame medians held in both series. The default runs
reported four drops before and three after across 40 seconds per build.
The 0.22 MiB increase in default RSS is smaller than run-to-run variation.
Neither series demonstrates a repeatable memory reduction or reaches
30% CPU. Changing a host application's global worker policy would be
inappropriate for an embedded player.

With `GST_DEBUG=GST_ELEMENT_FACTORY:4` outside the timed runs, playbin
created two `videoconvert` elements and one `videobalance` before.
The new graph creates one `videoconvert` and no `videobalance`. Both
use `avdec_h264`, `avdec_aac` and `videoflip`. Element counts alone
do not tell us how much pixel processing occurred. An element can pass
buffers through unchanged.

## Check conversion in isolation

To separate converter scheduling from rendering, process all 1,440
frames of the same file as fast as possible, without audio or GPUI.
Use four runs per setting in the same alternating order. Measure the
child process with Linux `wait4` (user plus system CPU time, peak RSS
and voluntary context switches). This includes startup and decoding.

```sh
for n in 0 1 1 0 0 1 1 0; do
  gst-launch-1.0 -q filesrc location="clips/real/Big Buck Bunny.mp4" ! \
    qtdemux ! h264parse ! avdec_h264 max-threads=1 ! \
    videoflip video-direction=auto ! videoconvert n-threads="$n" ! \
    video/x-raw,format=BGRA ! fakesink sync=false
done
```

| Conversion | CPU seconds | Peak RSS MiB | Voluntary context switches |
| --- | ---: | ---: | ---: |
| Automatic (0) | 1.655 | 45.28 | 2,834 |
| Streaming thread (1) | 1.516 | 45.30 | 49.5 |

One thread avoids most worker handoffs for this small picture. This
test has no presentation clock and cannot measure playback drops.
Check higher frame rates on slower machines separately. In a visual
check of the full player, pausing and seeking to the same timeline
position gave identical Xvfb screenshots (zero different pixels).

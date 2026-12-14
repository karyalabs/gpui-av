# E24 — Can the image shader do less work per pixel?

## Question

[E18](../e18-composition/) measured high software rendering cost even
for a paused, already uploaded picture. [E19](../e19-opaque/) tested an
opacity scan and disabling blending. Can we instead skip the shader's
effect checks without reading any image bytes? How much CPU do renderer
threads account for alongside the [mpv reference](../e13-reference/)?

## Approach

The [patch](simple.patch) adds one wgpu fragment entry point that returns
the same filtered texture sample directly. Select it only when every
sprite in the existing color batch has square corners, no grayscale
effect and opacity exactly one, and the target uses straight alpha.
This is the result of GPUI's existing simple branch for those inputs.
Images can still contain translucent pixels. Retain the blend state,
vertex clipping, layout, depth, filtering, texture lifetimes and draw
order. Mixed or ineligible batches use the original pipeline. The check
is per sprite and the extra pipeline costs memory even on idle windows.

The patch applies only in a disposable copy of the verified renderer.
No GPUI dependency change, compositor bypass, overlay or reduced
resolution. No combination with earlier patches.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1×, Mesa lavapipe software Vulkan, GStreamer 1.26.2, GPUI 0.3.16,
Rust 1.100.1. No GPU device, physical sound output or HDR panel.
Same SHA-256 verified *Big Buck Bunny* H.264/AAC 640×360 sample,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Muted, 800×530 window with controls, 800×450 picture. mpv 0.40.0 uses
software decoding, x11 output, null audio and an always-visible OSC.
Its controls overlay the picture and gpui-av puts them below it.

[Direct](paired.jsonl) alternates stock and patched GPUI in AB, BA,
AB, BA order. [Repeat](threads.jsonl) runs mpv, stock, patched, patched,
stock, mpv twice with thread and memory counters. Each process warms
up for three seconds after first picture or playback restart and plays
for ten measured seconds. CPU covers the process across all threads,
100% per core. Xvfb is separate. RSS is an end-of-playback sample in
MiB. Median per process except summed frames. After playback measure
two seconds of paused CPU, seek and release using the E13 protocol.
GPUI checks 20 paused seeks per process. mpv checks one. Frame counters,
startup and sync observations have different definitions across players.

## Results

| Metric | Direct stock → patch | Repeat stock → patch | Pooled stock → patch |
| --- | ---: | ---: | ---: |
| CPU % | 39.73 → 38.06 | 43.76 → 36.28 | 43.08 → 36.28 |
| RSS MiB | 169.96 → 171.29 | 170.61 → 171.09 | 170.46 → 171.09 |
| Submitted | 949 → 953 | 951 → 956 | 1,900 → 1,909 |
| Drops | 10 → 6 | 8 → 3 | 18 → 9 |
| Worst clock offset per run, ms | 46.11 → 61.49 | 55.78 → 46.03 | 55.28 → 51.34 |
| First picture, ms | 552.77 → 561.50 | 503.34 → 518.87 | 523.71 → 528.93 |
| Paused CPU % | 0.50 → 0.45 | 0.66 → 0.47 | 0.53 → 0.46 |
| Paused seek p95, ms | 64.69 → 84.29 | 71.24 → 61.78 | 65.17 → 72.25 |
| RSS after release, MiB | 165.04 → 166.57 | 165.73 → 166.23 | 165.73 → 166.28 |

Compare adjacent runs as pairs to account for changes in machine load.
The patch reduced CPU in six of eight pairs. The median within-pair change
was −5.16 percentage points, ranging from −11.69 to +5.31. **Every pair
used more RSS**, median +1.07 MiB. Seek p95 moved in both directions,
median paired change −0.60 ms. Pooled values above take the median of
all eight observations per build independently. Two stock runs account
for 16 of 18 drops. No claim of improved frame delivery.

### Where the CPU went

The repeat included four mpv runs at **18.75% CPU and 79.89 MiB RSS**
with zero renderer and decoder drops. In that series stock GPUI consumed
2.33 times as much CPU and 2.14 times the RSS. Neither GPUI build met
the playback goal. This comparison applies only to this CPU-only host
and these playback settings.

[Linux task counters](../e13-reference/) give an approximate breakdown
for eight seconds within each longer playback run. The GPUI interval
starts four seconds after launch. mpv starts four seconds after its
playback restart. Sum related names per run and then take the median.
Each number is a percentage of one core.

| Thread names | Stock | Patched |
| --- | ---: | ---: |
| llvmpipe workers | 23.93 | 21.05 |
| WSI swapchain threads | 3.06 | 2.81 |
| GPUI main | 6.18 | 4.56 |
| GStreamer video, audio, multiqueue and demux tasks | 6.50 | 5.87 |
| Other threads named after the executable | 3.00 | 2.31 |

For mpv the video output thread measured 8.00%, worker threads 4.62%,
H.264 threads 2.31%, Lua controls 2.06% and main thread 1.31%. These
labels identify workers, not individual functions. Decoding, conversion,
copying and callbacks can share a streaming thread. Task churn, counter
rounding and separate medians prevent exact reconciliation to process
CPU. Seeing changes in unrelated thread groups also limits how much of
the process delta we can attribute to shader selection.

### Decision

Keep the patch available for experiments only. The cost of rasterizing
the window in software still dominates. A useful follow-up is to test
whether a renderer can use one pipeline for common rectangular images
without the memory cost of a second one. Recheck on actual GPU hardware
before proposing a GPUI default change.

## Verification

Stock, patched and traced builds returned byte-identical RGB output for
two 640×480 [window captures](pixels.txt). The first includes opaque,
gradient-alpha, single-transparent-pixel, faded, rounded and packed images.
Four batches used the new shader. The other two used the original shader.
Making the packed image grayscale moved it back to the original shader.
In a separate traced run with the film and controls, all 311 color batches
used the new shader. Logging was off during the timed runs. All 320
paused seeks in the two GPUI series returned an exact picture timestamp.
These checks do not establish pixel parity for every scene or device.

## Reproduce

Use a dedicated Xvfb server with its process ID in SERVER_PID. Install
Python 3.12+, psutil, mpv, xwininfo, ImageMagick 6, Rust and system
GStreamer plugins. From this revision in the repository root run

```bash
set -eu
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
root=$(mktemp -d)
exp=experiments/e24-simple
python3 "$exp/prepare.py" "$root/renderer"
python3 "$exp/prepare.py" --trace "$root/instrumented"
build_player() {
  name=$1
  shift
  mkdir "$root/$name"
  git archive HEAD | tar -x -C "$root/$name"
  cargo "$@" build --offline --release --manifest-path "$root/$name/Cargo.toml" \
    --target-dir "$root/$name/target" -p gpui-av-lab --example pacing --example opacity
}
build_player stock
build_player patched --config "$root/renderer/gpui-av.toml"
build_player traced --config "$root/instrumented/gpui-av.toml"
bin=target/release/examples
python3 "$exp/check.py" "$root/stock/$bin/opacity" "$root/patched/$bin/opacity" \
  "$root/traced/$bin/opacity"
"$root/traced/$bin/pacing" "clips/real/Big Buck Bunny.mp4" --controls 2>"$root/trace"
grep 'E24 plain=' "$root/trace" | sort | uniq -c
python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$root/stock/$bin/pacing" "$root/patched/$bin/pacing" --lifecycle \
  --x-server-pid "$SERVER_PID" >"$root/paired.jsonl"
python3 "$exp/compare_threads.py" "$root/stock/$bin/pacing" \
  "$root/patched/$bin/pacing" >"$root/threads.jsonl"
python3 "$exp/summary.py" "$root"
python3 -m unittest discover -s experiments/e13-reference
```

## Attribution

The patch modifies Zed Industries' GPUI [color sprite shader](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/shaders.wgsl)
and [batch selection](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_renderer.rs).
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). Both files carry modification
notices and the preparation helper retains the original license.
Credit to Daniel Bohan Zhu's [gpui-media scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for the in-scene rendering direction ([Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml)).
See [E9](../e9-renderer/) for earlier architecture research and
[E13](../e13-reference/) for mpv and psutil implementation credits
and licenses. The independent profiler reads Linux
[task stat fields](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html).
No third-party binaries are distributed.

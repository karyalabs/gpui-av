# E33 — Does perspective interpolation cost CPU in the 2D player?

[E31](../e31-display/) attributed a median 21.18% of one core to
llvmpipe workers in the stock full player. [E24](../e24-simple/) added
a second pipeline for plain images at a memory cost. Can a single
pipeline retain all effects with cheaper coordinate interpolation?

## Experiment

GPUI's `vs_poly_sprite` clips each image against its mask and calls
`to_device_position_impl`. In this renderer all output vertices have
homogeneous w = 1. For an interpolated texture coordinate, perspective
correction divides the weighted sum of attribute/w by the weighted sum
of 1/w. With constant w this reduces to linear interpolation. A driver
may already eliminate the redundant work. Floating point differences
could also move a texture sample enough to change its final color.

The [experiment patch](linear.patch) changes only how the GPU
interpolates the tile coordinate between vertices of color images.
The [WGSL specification](https://www.w3.org/TR/WGSL/#interpolation)
defines the default as perspective. Explicit linear interpolation
retains center sampling. The texture sampler, filter, clipping, shader
effects, blend state, atlas, decoder and frame scheduling stay unchanged.
A future shader with varying w would require a fresh evaluation.

## Setup

Debian 13 on an Intel Xeon Platinum 8573C with a four-core quota and
16 GiB. Dedicated 1280×800 Xvfb at 1×, Mesa lavapipe software Vulkan,
Rust 1.100.1, GStreamer 1.26.2, gpui-pre 0.3.16 and mpv 0.40.0.
No hardware GPU, speakers or HDR panel. The same SHA-256 verified
640×360 H.264/AAC *Big Buck Bunny* MP4 in every trial, © Blender
Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
The GPUI image presenter displays an 800×450 picture with controls
inside an 800×530 window. No overlay. Muted with automatic GStreamer
fallback and mpv null audio. mpv uses its own 800×530 X11 window.

[Direct comparison](paired.jsonl) runs stock, linear, linear, stock
twice. [Repeat](threads.jsonl) brackets each four-run group with mpv.
All are new processes. Warm up for three seconds after the first
observed picture or mpv playback restart. Measure ten seconds of
process CPU (100% = one core) and RSS at the end. External display
work is excluded from player CPU. The direct series also measures
Xvfb. The repeat samples eight seconds of Linux thread counters
inside the longer interval. See [E13](../e13-reference/) for limits.
The [E24 driver](../e24-simple/compare_threads.py) now supplies the
visible mode and no extra display PID required by E31's new arguments.

## Results

Medians over four processes per build per series, eight when pooled.
Submissions and drops are totals. The first column of each pair is
stock and the second is linear. P95 is calculated per 20 paused seeks.

| Metric | Direct | Repeat | Pooled |
| --- | ---: | ---: | ---: |
| Process CPU % | 34.03 → 34.88 | 31.73 → 31.03 | 33.17 → 33.08 |
| RSS MiB | 169.85 → 170.70 | 170.65 → 170.07 | 170.33 → 170.51 |
| Submitted frames | 958 → 957 | 957 → 958 | 1,915 → 1,915 |
| Reported drops | 2 → 3 | 3 → 2 | 5 → 5 |
| Worst clock offset ms | 31.42 → 39.05 | 38.99 → 31.40 | 37.40 → 35.59 |
| First picture ms | 407.55 → 569.33 | 563.12 → 565.28 | 532.54 → 565.28 |
| Paused CPU % | 0.73 → 0.59 | 0.44 → 0.44 | 0.51 → 0.56 |
| Paused seek p95 ms | 66.85 → 62.90 | 54.24 → 55.13 | 60.23 → 62.08 |
| RSS after release MiB | 165.72 → 166.09 | 166.02 → 165.99 | 166.02 → 166.06 |

The repeat measured 18.93% → 18.24% for llvmpipe workers and
3.69% → 3.44% for the main thread. mpv measured 17.90% for its entire
process, 79.91 MiB RSS and zero renderer or decoder drops. Frame
counters have different boundaries. These figures cannot verify
scanout or physical sync.

All 320 GPUI paused seeks reported the target picture timestamp.
[Pixel checks](pixels.txt) compared RGB bytes for four pairs of
640×480 test windows. Original and high-frequency patterned strips
each ran with and without grayscale on the packed image. The patterns
include a 1.25× scale matching the movie, gradients of alpha, an
isolated transparent pixel, rounded corners and faded content. No
RGB channel changed. Other drivers and fractional clipping remain
untested.

**Decision.** Keep the default shader. Across the eight pairs the
patched build used less CPU in four and less RSS in four. The median
paired CPU change was −0.26 points and the paired RSS change was
+0.24 MiB. Two patched runs below 30% with no drops did not reproduce
consistently. This patch stays local to the experiment.

## Reproduce

Use an idle Xvfb display at 1× with DISPLAY and SERVER_PID set.
Install Rust, GStreamer, mpv, Python 3.12+, psutil, xwininfo and
ImageMagick 6. Run from the repository root at this revision.

```bash
set -eu
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
d=experiments/e33-interpolation
root=$(mktemp -d)
python3 - "$root" <<'PY'
from pathlib import Path
import runpy, sys
prepare = runpy.run_path("scripts/prepare-gpui.py")["prepare"]
prepare(Path(sys.argv[1]) / "renderer", True,
        Path("experiments/e33-interpolation/linear.patch").resolve())
PY
mkdir "$root/app"
git archive HEAD | tar -xC "$root/app"
for mode in stock linear; do
    if [ "$mode" = stock ]; then
        set -- --locked
    else
        set -- --config "$root/renderer/gpui-av.toml" --manifest-path "$root/app/Cargo.toml"
    fi
    cargo build "$@" --offline --release --target-dir "$root/$mode" \
        -p gpui-av-lab --example pacing --example opacity
done
a="$root/stock/release/examples"
b="$root/linear/release/examples"
python3 experiments/e2-gstreamer/frame-pacing/compare.py "$a/pacing" "$b/pacing" \
    --lifecycle --x-server-pid "$SERVER_PID" > "$root/paired.jsonl"
python3 experiments/e24-simple/compare_threads.py "$a/pacing" "$b/pacing" > "$root/threads.jsonl"
python3 experiments/e24-simple/summary.py "$root"
python3 "$d/check.py" "$a/opacity" "$b/opacity" --pattern
python3 -m unittest discover -s experiments/e24-simple
```

## Credit

The patch adapts [Zed Industries' GPUI shader](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/shaders.wgsl),
copyright 2022–2025 Zed Industries, Inc. Verified the renderer
manifest declares Apache-2.0 and the [license](../../patches/LICENSE-APACHE)
matches the source archive. The patch marks the modified file and
the build retains the original license. Credit to Daniel Bohan Zhu's
[gpui-media scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for the in-scene direction ([Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml)).
See [E13](../e13-reference/) for mpv and psutil credits and licenses.

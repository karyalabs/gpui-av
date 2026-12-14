# E37 — Can a video window skip GPUI's depth buffer?

## Question

[E36](../e36-mappings/) found a large increase in memory and CPU
between windowless decoding and a visible player. The 800×530 window
contains one large picture, very little overlap and a separate control
strip. Does it benefit from GPUI's opaque rectangle pass?

## Design

GPUI normally draws solid unrounded borderless rectangles in reverse
order first. It uses a depth test to avoid shading obscured content.
The color pass skips those rectangles. Each quad has a depth based on
its index, and GPUI sets a viewport depth per batch for other content.

The [experimental patch](painter.patch) keeps GPUI's existing scene
batches and paints all rectangles with the normal quad pipeline in
scene order. Remove the opaque pipeline, its draw, the depth attachment
and the per-batch viewport changes. Keep the vertex format and shader
uniform layout, including the unused depth scale. The clear color,
alpha blending, image filtering, scrolling masks and layout are
unchanged. No edits to GPUI dependencies in the workspace.

This removes a nominal 800 × 530 × 4 bytes (1.62 MiB) of Depth32Float
storage. Actual backing depends on the driver. The tradeoff is that
an opaque panel covering a picture can now cause both to be shaded.
A browser or editor with many overlapping panels can have a different
result. This experiment changes the whole renderer, including windows
without video. It is unsuitable as a general recommendation based on
one video scene.

## Setup

Compare d46aed3 with the renderer change. Debian 13, Xeon Platinum
8573C, four-core quota, 16 GiB, Rust 1.100.1, GPUI 0.3.16, GStreamer
1.26.2, Xvfb 1280×800 at 1×, Mesa lavapipe software Vulkan. Muted,
no GPU or sound card. Same SHA-256 checked 640×360 H.264/AAC MP4
sample of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Full 800×530 player with an 800×450 picture and live controls.
No native overlay, decoder change or other GPUI patches.

[Paired runs](paired.jsonl) in ABBA order twice, alternating the
starting build per pair. Fresh process, three seconds warmup after
first picture, ten seconds active, two paused, twenty paused seeks
and release. CPU counts all process threads with 100% per core.
Combined CPU includes the dedicated X server. Sample RSS and
proportional memory (PSS) at the end of playback. PSS divides shared
pages among users. Measure RSS again 500 ms after release with the
window still open. Compare picture timestamps with the [E35 packet
audit](../e35-accounting/). Count submissions, not physical scanout.
Clock offset uses the worst observed picture-to-player-clock distance
per process. It cannot verify physical lip sync.

[Repeat](threads.jsonl) compares mpv, stock, patched, patched, stock,
mpv twice with Linux thread measurements. See [E24](../e24-simple/)
for grouping and [E13](../e13-reference/) for reference licensing and
timing boundaries. mpv 0.40.0 uses software decode, x11 output, null
audio and its own controls over the picture. Thread samples cover
eight seconds and omit short-lived threads. Compare process totals
over ten seconds. Warm caches and shared host load can affect both.

## Results

Medians except frame totals. Per-process p95 for seeks. Pooled medians
take all eight processes per build together. The direct series
measured 39.03% → 36.28% combined player and display-server CPU.

| Metric | Direct stock → painter | Repeat stock → painter | Pooled stock → painter |
| --- | ---: | ---: | ---: |
| Process CPU % | 36.33 → 33.38 | 30.65 → 30.77 | 32.60 → 31.16 |
| RSS MiB | 171.06 → 166.98 | 169.69 → 166.64 | 170.12 → 166.77 |
| Submitted / packet span | 955/962 → 959/961 | 960/960 → 959/960 | 1915/1922 → 1918/1921 |
| Drops | 7 → 2 | 0 → 1 | 7 → 3 |
| Clock offset ms | 48.59 → 40.16 | 21.54 → 58.08 | 33.48 → 47.65 |
| First picture ms | 498.41 → 451.91 | 428.27 → 546.71 | 447.73 → 451.91 |
| Paused CPU % | 0.47 → 0.47 | 0.38 → 0.46 | 0.40 → 0.46 |
| Paused seek p95 ms | 61.22 → 76.04 | 53.12 → 49.47 | 57.34 → 70.21 |
| RSS after release MiB | 166.30 → 164.73 | 165.66 → 164.49 | 166.12 → 164.65 |

The packet span uses actual timestamps at both boundaries. All 16
GPUI windows balanced exactly. Every paused seek (320 total) showed
the requested timestamp. One patched run reached 29.18% CPU at
240/240. Neither series met the target consistently. The mpv repeat
measured 16.40% CPU and 79.90 MiB RSS with no reported drops.

The median within-pair RSS change was −3.18 MiB with seven of eight
pairs lower. PSS fell from 160.58 to 156.48 MiB in the first series
and from 159.09 to 156.18 MiB in the repeat. The saving exceeds the
nominal texture size. The experiment also removes a pipeline, and
the totals include driver memory and allocation effects. They cannot
identify the exact contribution of each change.

CPU was lower in five pairs with a median paired change of −0.60
percentage points. In the repeat, llvmpipe worker CPU fell from
19.99% to 18.56% while GStreamer queue and demux CPU rose from 4.37%
to 4.94% and main thread CPU rose from 3.25% to 3.56%. No reliable
whole-process CPU improvement. Median paired p95 seek change was
+7.29 ms. Independent medians need not match paired differences.

[Four original RGB checks](pixels.txt) covered alpha ramps, fades,
rounding, grayscale and scaled patterns. The [overlap check](layers.py)
places a clipped solid panel above images and another image above
the panel. A solid and a translucent rectangle cross the foreground
image. [All channels matched](layers.txt) at 640×480 and 1× scale.
These checks do not cover every GPUI primitive or GPU.

**Decision.** Expose painter order only as a local memory experiment
through the [installer](../../patches/README.md). Keep stock GPUI
for ordinary use. Test opaque occlusion, scrolling panels, captions,
fractional scales and physical GPUs before considering upstream work.
The next renderer comparison should measure overdraw with the same
video both partially covered and completely unobscured.

## Reproduce

Use a dedicated X server, DISPLAY and SERVER_PID set, a writable
shader cache, system GStreamer, ffprobe, xwininfo and ImageMagick 6.
Install mpv and Python 3.12+ with psutil as for [E13](../e13-reference/).
Start at this experiment's revision. A disposable application copy
keeps the renderer override and generated lockfile outside the checkout.

```bash
set -eu
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
d=experiments/e37-painter
root=$(mktemp -d)
python3 scripts/prepare-gpui.py --offline --variant painter "$root/renderer"
mkdir "$root/app"
git archive HEAD | tar -xC "$root/app"
for mode in stock painter; do
    if [ "$mode" = stock ]; then
        set -- --locked
    else
        set -- --config "$root/renderer/gpui-av.toml" --manifest-path "$root/app/Cargo.toml"
    fi
    cargo build "$@" --offline --release --target-dir "$root/$mode" \
        -p gpui-av-lab --example pacing --example opacity
done
a="$root/stock/release/examples"
b="$root/painter/release/examples"
python3 experiments/e33-interpolation/check.py "$a/opacity" "$b/opacity" --pattern
python3 "$d/layers.py" "$a/opacity" "$b/opacity"
GPUI_AV_MEMORY=1 python3 experiments/e2-gstreamer/frame-pacing/compare.py \
    "$a/pacing" "$b/pacing" --lifecycle --x-server-pid "$SERVER_PID" > "$root/paired.jsonl"
python3 experiments/e24-simple/compare_threads.py "$a/pacing" "$b/pacing" > "$root/threads.jsonl"
python3 "$d/summary.py" "$root/paired.jsonl" "$root/threads.jsonl"
python3 experiments/e24-simple/summary.py "$root"
python3 scripts/test-prepare-gpui.py
```

## Credit

The patch adapts Zed Industries' [wgpu renderer](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_renderer.rs)
and [quad shaders](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/shaders.wgsl)
using GPUI's [scene batch order](https://docs.rs/crate/gpui-pre/0.3.16/source/src/scene.rs).
Copyright 2022–2025 Zed Industries, Inc. Verified the renderer's
Apache-2.0 manifest and a byte match with the [retained license](../../patches/LICENSE-APACHE).
The patch marks both modified files. Credit Daniel Bohan Zhu's
[gpui-media](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for the in-scene video approach under the
[Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml).

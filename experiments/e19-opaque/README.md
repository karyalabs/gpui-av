# E19 — Can verified opaque images skip destination blending?

## Question

[E18](../e18-composition/) showed that even a frozen picture is
expensive to repaint on software Vulkan. For opaque video, how much
does blending cost after we include the cost of proving opacity?
Can we retain transparency and rounded edges elsewhere in the scene?

## Design

The [experimental patch](opaque.patch) applies only to GPUI's wgpu
renderer. It checks dedicated color images at upload. The image must
fill the texture, have exactly four bytes per pixel and have 255 in
every alpha byte. The check reduces all alpha bytes with bitwise AND,
without trusting the codec, container or the first pixel. Both BGRA and
RGBA have alpha last. At 640×360 this adds a pass over 900 KiB per
frame, about 21 MiB/s at 24 fps. The bandwidth cost grows with resolution.

Each new texture starts with opacity unknown. The result travels with
the view and generation in the binding cache. A recycled ID with a new
generation gets new metadata. A whole batch can skip blending only
when the texture is verified opaque and every sprite has opacity 1 and
zero radii. Otherwise GPUI uses its original pipeline. This avoids a
batch split. Packed images, glyphs and other shared textures are
ineligible. The second pipeline shares the original shaders, geometry,
filtering, color format and clipping. Only its blend state changes.
The extra pipeline and texture metadata can increase memory use.

## Setup

Base 79dd531. Debian 13, Xeon Platinum 8573C, four-core quota and
16 GiB, software Vulkan via Mesa lavapipe, dedicated 1280×800 Xvfb,
GPUI 0.3.16, wgpu 30.0.2, GStreamer 1.26.2 and Rust 1.100.1. No
physical GPU, audio device or HDR display. SHA-256 verified 640×360
H.264/AAC excerpt of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Full
800×530 player with 800×450 picture, controls, muted playback,
stock image presentation, no overlay. No texture reuse or shader patch.

Each series compares stock GPUI with the blend change using the
[E13 lifecycle protocol](../e13-reference/). Four pairs in AB, BA,
AB, BA order. Fresh processes, three seconds of warmup after first
picture, ten measured seconds, pause, twenty paused seeks and release.
CPU is process time across all threads as a percentage of one core.
Xvfb CPU is separately logged. RSS is end-of-phase resident memory.
The post-release sample is taken 500 ms after the player is released
with an empty GPUI window still open. The drift estimate is relative
to the media clock when submitting a frame. No physical sync measurement.

## Results

Each cell compares stock → patched. Medians except for total submissions
and reported drops, which cover 40 seconds per build per series. Pooled
medians use the eight individual runs on each side.

| Metric | [First](direct.jsonl) | [Repeat](repeat.jsonl) | Pooled |
| --- | ---: | ---: | ---: |
| CPU % | 39.04 → 36.88 | 35.42 → 36.04 | 37.05 → 36.18 |
| CPU including Xvfb % | 42.14 → 39.88 | 38.12 → 39.39 | 40.00 → 39.39 |
| RSS MiB | 170.35 → 171.92 | 170.52 → 171.86 | 170.35 → 171.91 |
| Submitted fps | 23.80 → 23.85 | 23.95 → 24.00 | 23.90 → 24.00 |
| Total submissions | 952 → 954 | 958 → 960 | 1910 → 1914 |
| Total drops | 7 → 6 | 2 → 0 | 9 → 6 |
| Maximum drift ms | 65.79 → 57.72 | 37.08 → 31.16 | 50.17 → 33.65 |
| First picture ms | 632 → 503 | 467 → 502 | 545 → 503 |
| Paused CPU % | 0.54 → 0.47 | 0.46 → 0.44 | 0.47 → 0.45 |
| p95 paused seek to picture ms | 69.25 → 61.84 | 68.71 → 63.32 | 69.25 → 62.37 |
| Post-release RSS MiB | 165.80 → 166.99 | 166.15 → 166.85 | 166.01 → 166.90 |

**Decision.** Keep stock GPUI. The prototype used less process CPU
in six pairs, but the repeat median went the other way and both series
used more memory. Four extra submissions over 80 seconds cannot
establish a frame delivery improvement on this host. The comparison
includes the scan and extra pipeline, so it bounds the value of this
specific approach without measuring the blend operation in isolation.
The full player still exceeds 30% of one core. Before testing a second
pipeline again, investigate whether the decoder can prove opacity at
negotiation and profile its memory cost separately from the renderer.

## Correctness

[Fixture](../../lab/examples/opacity.rs) and [RGB comparison](check.py)
test an opaque image, horizontal alpha ramp, single fully transparent
last pixel, 50% element opacity, rounded corners and a packed image.
All three builds (stock, patched, instrumented) produced [identical
RGB bytes](pixels.txt) for the 640×480 window. The traced build used
one direct batch and five blended batches. A separate traced video run
with controls recorded 312 direct and zero blended color image batches
over startup, warmup and playback. The timed comparison uses the build
without trace logging. Batch counts include redraws and are independent
of the number of distinct video submissions.

These checks cover an opaque window at 1× on this host. They do not
establish pixel equivalence on a physical GPU, a transparent swapchain,
an HDR target, other backends or every possible scene.

## Reproduce

Run from the repository root with Python 3.12+, Git, Rust, GStreamer,
ImageMagick 6, xwininfo and a dedicated Xvfb display at scale 1. Set
SERVER_PID to its process ID. The helper verifies the pinned crate
checksum and writes a new local directory for each variant. Keep
Cargo.lock changes in disposable source copies.

```sh
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
root=$(mktemp -d)
exp=experiments/e19-opaque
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
grep 'E19 replace=' "$root/trace" | sort | uniq -c
for series in direct repeat; do
  python3 experiments/e2-gstreamer/frame-pacing/compare.py \
    "$root/stock/$bin/pacing" "$root/patched/$bin/pacing" --lifecycle \
    --x-server-pid "$SERVER_PID" >"$root/$series.jsonl"
done
```

## Attribution

The changes build on Zed Industries' GPUI [dedicated texture allocator](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_atlas.rs)
and [sprite batching and pipeline selection](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_renderer.rs).
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). Both changed files carry
modification notices. The preparation helper preserves the original
license and copyright in each extracted crate. The opacity reduction
and batch selection experiment was implemented here. Credit to Daniel
Bohan Zhu's [gpui-media scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for the in-scene rendering direction ([Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml)).
See [E9](../e9-renderer/) for related architecture research and credits.

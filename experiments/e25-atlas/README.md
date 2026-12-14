# E25 — How much memory does a small transport need for glyphs and icons?

## Question

[E18](../e18-composition/) measured about 9.7 MiB more RSS with controls
than with a plain strip below the picture. How much comes from first
drawing text and icons? Can smaller initial mask textures save memory with
the same rendering quality? Can they offset the memory cost of the
[E24 shader](../e24-simple/) during playback?

## Design

Stock wgpu GPUI packs small glyphs and SVG masks into 1024×1024 textures.
On the test machine, monochrome masks use one byte per pixel while
subpixel text uses four. Together the first two pages require 5 MiB of
texture data before alignment and driver costs. A 256×256 page of each
kind requires 0.3125 MiB. The difference is 4.6875 MiB per atlas that
uses both, independent of how many controls share it.

The [compact patch](compact.patch) applies only to the first live packed
non-image page of each of those two kinds when its initial tile fits
within 128×128. Keep dedicated textures, packed images, color sprites
and larger first tiles on the existing path. On overflow GPUI can
allocate its usual 1024×1024 page. Previously issued tiles keep their
positions. The patch leaves the font, subpixel settings, antialiasing,
icon paths, hit areas, clipping and video frames unchanged.

A larger host can end up with an extra page and more texture switches.
The patch applies to the whole app. It should be assessed on the host's
actual workload. A window already using both mask kinds can share them
with the controls, so these numbers are not a per-player fee.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1× with Mesa lavapipe software Vulkan. Rust 1.100.1, GStreamer 1.26.2,
gpui-pre 0.3.16. No hardware GPU, audio device or HDR panel. Three
builds in forward, reverse, forward, reverse order. Each trial is a new
process. Compact applies E25 only. Combined adds E24's plain color
sprite pipeline. No overlay, texture reuse patch or reduced picture.

### [Panel probe](panels.jsonl)

Open an 800×530 window with a solid background. Add one set of elements,
then both, then a larger text sample. Run both loading orders. Text uses
the clock characters and loading label. Icons use all twelve actual
control paths and button styles. The larger sample adds twelve sizes
of mixed-case letters and digits. This is a static allocation probe
without a decoder or ticking clock. No playback numbers come from it.

Wait 750 ms after each change, check the panel rendered, and read Linux
smaps_rollup. PSS divides shared pages among processes. Measure the
increment within each process, then take the median over four trials.
The first trial also allows an extra second after each sample for window
capture. [Pixel checks](check.py) require distinct images at every step
and identical 800×530 RGB bytes across the three builds in both orders.
All checks passed. Hashes are in the first trial of each group.

| First element | Build | First increment MiB | Second increment MiB | Both vs blank MiB | Larger sample vs blank MiB |
| --- | --- | ---: | ---: | ---: | ---: |
| Text | Stock | 8.15 | 2.56 | 10.72 | 13.84 |
| Text | Compact | 4.51 | 1.56 | 6.11 | 13.20 |
| Text | Combined | 4.28 | 1.71 | 6.00 | 13.13 |
| Icons | Stock | 4.88 | 6.07 | 10.97 | 13.96 |
| Icons | Compact | 4.00 | 2.25 | 6.23 | 13.24 |
| Icons | Combined | 3.95 | 2.23 | 6.16 | 13.19 |

The first draw can also initialize shaders, font machinery and caches.
The cost of adding each group depends on order. The saving with both
groups matches the predicted reduction closely. Most of it disappears
with larger text coverage. Independent medians need not add up.

### [Full video player](playback.jsonl)

Use the SHA-256 verified 640×360 H.264/AAC excerpt of *Big Buck Bunny*,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Muted, 800×530 window with the full shared controls and 800×450 video.
After the first submitted picture warm up for three seconds and play
for ten seconds. Sample CPU for the process as percent of one core
and record end-of-interval memory. Xvfb is separate. Measure paused CPU
for two seconds, perform 20 paused seeks, release the player and sample
RSS 500 ms later with the window still open. See [E13](../e13-reference/)
for thread accounting and [E23](../e23-seeking/) for seek checks.
Report medians except for summed submissions and drops over 40 seconds
per build. The clock metric is the median of session maxima. No
measurement here establishes display scanout or physical audio sync.

| Metric | Stock | Compact | Combined |
| --- | ---: | ---: | ---: |
| CPU % | 36.12 | 37.04 | 36.33 |
| RSS MiB | 170.56 | 163.93 | 164.12 |
| PSS MiB | 160.03 | 153.38 | 153.55 |
| Shared-memory component of PSS MiB | 16.51 | 10.05 | 10.05 |
| Private memory MiB | 150.43 | 143.78 | 143.94 |
| Submitted / dropped | 956 / 4 | 958 / 2 | 957 / 3 |
| Clock offset ms | 51.85 | 40.55 | 42.69 |
| First picture ms | 536.40 | 468.54 | 567.65 |
| Paused CPU % | 0.72 | 0.51 | 0.69 |
| Paused seek p95 ms | 60.41 | 60.96 | 73.80 |
| RSS after release MiB | 164.07 | 161.90 | 162.15 |

In all four trials each patched build used less RSS than its stock
counterpart. Median paired changes were −6.83 MiB compact and −6.39 MiB
combined. Most of the PSS difference appears in the shared-memory
component. The measured difference exceeds the raw page size saving.
Process accounting includes driver and temporary allocations. The
additional reduction cannot be attributed to the two textures alone.

CPU fell in two of four pairs with compact and three of four with
combined. Median paired changes were +1.50 and −0.89 percentage points
respectively. The table uses independent medians, which can differ
from the median of pair differences. All 240 submitted seek pictures
matched the requested timestamps. No configuration reached 30% CPU.
The small drop counts cannot establish a frame delivery improvement.

## Decision

Offer compact masks as an opt-in experiment for small windows. Keep
stock GPUI as the default. The E24 CPU result did not repeat as a clear
win in this combination. Monitor larger hosts for extra page switches,
test higher scale factors and measure physical GPU allocations before
proposing an upstream change. This test leaves host integration open.

## Reproduce

Use Python 3.12+, psutil, Git, system GStreamer plugins, ImageMagick 6,
xwininfo and a dedicated Xvfb server at scale 1. Run from this revision.

```bash
set -eu
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
root=$(mktemp -d)
exp=experiments/e25-atlas
python3 scripts/prepare-gpui.py --offline --variant compact "$root/compact-renderer"
python3 scripts/prepare-gpui.py --offline --variant combined "$root/combined-renderer"
build_player() {
  name=$1
  shift
  mkdir "$root/$name"
  git archive HEAD | tar -x -C "$root/$name"
  cargo "$@" build --offline --release --manifest-path "$root/$name/Cargo.toml" \
    --target-dir "$root/$name/target" -p gpui-av-lab --example atlas --example pacing
}
build_player stock
build_player compact --config "$root/compact-renderer/gpui-av.toml"
build_player combined --config "$root/combined-renderer/gpui-av.toml"
bin=target/release/examples
python3 "$exp/check.py" "$root/stock/$bin/atlas" "$root/compact/$bin/atlas" \
  "$root/combined/$bin/atlas" > "$root/panels.jsonl"
python3 "$exp/playback.py" "$root/stock/$bin/pacing" "$root/compact/$bin/pacing" \
  "$root/combined/$bin/pacing" > "$root/playback.jsonl"
python3 "$exp/summary.py" "$root"
```

## Attribution

The patch builds on Zed Industries' [wgpu atlas allocation and tile
lifetime code](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_atlas.rs).
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). The patch marks the modified
file and the helper retains the distribution's license. See
[E24](../e24-simple/) for the separate shader patch, its Zed credits
and the in-scene architecture credit to Daniel Bohan Zhu's gpui-media.
The GPUI overrides use verified local copies outside the registry.
The controls and SVG drawings are gpui-av's own. See
[E12](../e12-transport/) and the [spec](../../docs/spec.md) for the
transport design credit to Alexey Novikov and 2dubs LLC's Plays.

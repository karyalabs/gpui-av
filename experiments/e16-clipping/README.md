# E16 — What happens when a scrolling parent clips a playing video?

A view can have a positive width and height and still be entirely
outside its parent's mask. Previously it kept taking pictures from
the decoder, copying them, submitting images and waking the window.
Does honoring the mask actually save work while playback continues?

## Design

Intersect the element with the current GPUI content mask and then
check the fitted picture. If the intersection has no area, drop the
presentation guard and stop requesting animation frames for this
element. Keep the element in layout, paint any visible bars, and let
the existing session keep its clock, track selection and pending
picture. A second visible view retains its own guard. This uses the
[E11 deferred sample](../e11-backend/) on GStreamer.

Any positive picture overlap, including a partial pixel, still mounts.
A visible timeline can remain after the picture scrolls off the top.
In that case the shared controls use the existing 250 ms clock until
picture notifications resume or the bar disappears. This does not
detect occlusion by other applications, opaque siblings or a minimized
window. A host drawing custom controls independently of the picture
should drive any visible progress clock separately.

## Setup

Debian 13, Xeon Platinum 8573C, four-core CPU quota, 16 GiB RAM,
Rust 1.100.1, GPUI 0.3.16, GStreamer 1.26.2, dedicated Xvfb 1280×800
at 1×, Mesa lavapipe software Vulkan and a writable cache. No physical
GPU or sound device. Stock image path and complete controls in an
800×530 window. Muted playback, no native overlay or renderer patch.
Same SHA-256 verified 640×360 H.264/AAC excerpt of *Big Buck Bunny*,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Baseline 3a56ca9 plus the new lab example. Four fresh processes per
build in AB, BA, AB, BA order. Three seconds visible, then position
the whole player 550 px below the top inside a fixed overflow mask.
Allow 500 ms to settle and measure ten seconds. Verify the media
clock advances, pause and seek to eight seconds while clipped, show
a 32 px strip, resume fully visible playback, then show just the
controls by moving the player 460 px above the top. The regression
check requires no new picture submissions while masked, one on
paused return, continued presentation after resume and timeline
redraws when only the bar remains. The test checks clock position
and presentation counters, not pixel identity.

A separate [E13 lifecycle run](../e13-reference/) leaves the
full player visible throughout playback. Never compare clipped CPU
to the visible target. CPU is the player's process time relative
to one core. Memory is resident process memory at the end of the
sample, including the open window and renderer. Report medians
unless stated otherwise.

## Results

[Clipped player](clipped.jsonl). The two sides have the same layout.
The baseline submits pictures even though none are visible.

| Metric | Before | After |
| --- | ---: | ---: |
| Process CPU | 17.67% | 5.41% |
| RSS | 170.82 MiB | 169.44 MiB |
| Media clock advance | 10.00 s | 10.00 s |
| Root renders during ten seconds | 239 | 0 |
| Pictures submitted during ten seconds | 239 | 0 |
| Picture copies across the entire probe | 381 | 97.5 |
| Draws across the entire probe | 378 | 94.5 |
| New picture on paused return | 0 | 1 |
| Pictures in first second after resume | 23 | 23 |
| Renders per second with only controls showing | 24 | 4 |

Every pair used less CPU and RSS while clipped. CPU fell by 69.4%
relative to baseline. The player retains the last image and a pending
sample. The 1.38 MiB median RSS difference is small and the readings
overlap. Clipping does not stop decoding or free the renderer.

The baseline reported three missed submissions during the 40 masked
seconds. Afterward there are no submissions while hidden. The existing
GStreamer replacement counter still counts superseded offscreen
samples when the next paint takes the latest sample, a median of 253
at remount including the settling interval and paused seek. These
appear as `drops_on_return` in the log. A drop count spanning time
without a visible presenter therefore cannot measure visible cadence.
The separate visible run avoids this ambiguity.

### Continuously visible control

[First series](visible.jsonl) and [repeat](repeat.jsonl) used the same
binaries. Each series ran four pairs as above. Counts below are totals
for each side over the eight ten-second windows. Other columns are
medians of the eight individual processes per side.

| Metric | Before | After |
| --- | ---: | ---: |
| Process CPU | 41.12% | 40.17% |
| RSS | 170.68 MiB | 170.21 MiB |
| Pictures submitted | 1,910 | 1,913 |
| Pictures/s | 23.95 | 23.90 |
| Reported drops | 10 | 6 |
| First picture | 483.72 ms | 499.12 ms |
| Worst observed clock offset | 36.67 ms | 38.41 ms |
| Paused CPU | 0.59% | 0.53% |
| Paused seek p95 | 71.07 ms | 67.25 ms |
| RSS after release | 165.95 MiB | 165.24 MiB |

The first series had one drop before and two after. The repeat had
nine before and four after, with six in a single baseline run. The
small visible differences are within the spread of individual runs.
This does not establish faster visible playback. Keep the clipping
change for the reduction in invisible work. The fully visible target
remains open. Verify other native backends and browser overlay removal
on their respective platforms.

## Reproduce

From the repository root on Linux with a dedicated display, set
SERVER_PID to its Xvfb PID. Use separate target directories to avoid
accidentally comparing copies of the same executable.

```sh
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
old=$(mktemp -d)
git archive 3a56ca9 | tar -x -C "$old"
git show 4b37838:lab/examples/clipped.rs > "$old/lab/examples/clipped.rs"
cargo build --release --locked --manifest-path "$old/Cargo.toml" --target-dir "$old/target" \
  -p gpui-av-lab --example clipped --example pacing
cargo build --release --locked --target-dir target \
  -p gpui-av-lab --example clipped --example pacing
bin=target/release/examples
python3 experiments/e16-clipping/compare.py "$old/$bin/clipped" "$bin/clipped"
# Run the following twice for the two visible series.
python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$old/$bin/pacing" "$bin/pacing" --lifecycle --x-server-pid "$SERVER_PID"
```

## Credit

The implementation uses the public [GPUI window content mask](https://docs.rs/crate/gpui-pre/0.3.16/source/src/window.rs),
[child layout listener](https://docs.rs/crate/gpui-pre/0.3.16/source/src/elements/div.rs)
and [object fit geometry](https://docs.rs/crate/gpui-pre/0.3.16/source/src/style.rs)
from Zed Industries, Inc., Copyright 2022 - 2025, [Apache-2.0](https://docs.rs/crate/gpui-pre/0.3.16/source/LICENSE-APACHE).
The in-scene design credits Daniel Bohan Zhu's
[gpui-media](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
(Apache-2.0 option, [E9 source and license review](../e9-renderer/)).
The clipping behavior was implemented here. No external source or media
is included.

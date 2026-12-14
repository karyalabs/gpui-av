# E38 — Does drawing hidden pixels erase the painter saving?

[E37](../e37-painter/) removed GPUI's opaque rectangle prepass and
depth buffer. In an unobstructed player the most consistent benefit
was lower resident memory. What happens when an opaque panel covers
half the picture? Can the host avoid drawing that area using GPUI's
normal clipping, while keeping the same visible picture and controls?

## Three layouts

Run the same [full player](../../lab/examples/pacing.rs) with live
controls, a fixed 800×530 layout and an 800×450 picture. Add one
WebVTT cue from zero to 30 seconds so real caption text and a
translucent background appear throughout the measurement and seeks.

- **Open** leaves the whole picture visible. This is the only layout
  here relevant to the full-size CPU milestone.
- **Covered** draws an opaque 800×225 GPUI rectangle over the player.
  This is an ordinary sibling inside the same scene. Stock GPUI can
  reject hidden fragments using depth. The painter variant draws
  primitives in order, so it can shade the hidden area too.
- **Clipped** draws the identical rectangle. A 305 px tall viewport
  begins at y = 225. Inside it, the unchanged 530 px player starts at
  y = −225 relative to the viewport. The viewport clips overflow.
  This preserves the fit, visible picture coordinates and full control
  bar. The host must know that the occluder is opaque. A translucent
  sheet or rounded edge needs the underlying picture.

The decoder still produces the original frame. GPUI receives a full
image. The clipping comparison tests drawing work, with no deliberate
reduction in decoder output, submission rate or upload size. Neither
renderer uses a native overlay.

## Verification and setup

[Pixel check](pixels.py) on the verified movie paused at four seconds.
Compare the whole 800×530 RGB window with and without the sidecar cue.
Use the open stock window as reference for each state. In the other
layouts replace precisely the first 225 rows of that reference with
the expected panel color. Require different caption-on and caption-off
pixels in the visible picture, and exact equality to the corresponding
reference for each layout, including controls. [All checks](pixels.txt)
passed on both renderers. Only hashes are saved.

Debian 13, four-core quota on an Intel Xeon Platinum 8573C, 16 GiB,
Xvfb 1280×800 at 1×, software Vulkan via Mesa lavapipe, Rust 1.100.1,
GStreamer 1.26.2 and GPUI 0.3.16. Muted. No audio device, physical
GPU or HDR panel. The SHA-256 verified 640×360 H.264/AAC MP4 is
*Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

The [runner](compare.py) uses four blocks. Within each layout the
renderer order is stock then painter in blocks one and three, reversed
in two and four. Reverse layout order within each pair of blocks and
rotate the starting layout for the second pair. Each trial starts a
fresh process, warms up three seconds after first picture and measures
ten seconds of playback. CPU is the player process total relative to
one core, excluding Xvfb. Sample RSS and PSS at the end of active
playback. PSS apportions shared pages among processes. Measure paused
CPU over two seconds and then seek 20 times before releasing the
player and sampling RSS again 500 ms later. Use the [E35 packet
audit](../e35-accounting/) to verify the span from the last submitted
picture at each boundary. These are submissions, not scanout. Clock
offset is the largest observed distance between the picture timestamp
and player clock per process. Physical lip sync remains unmeasured.

## Results

[All 24 processes](runs.jsonl), four per column. Medians except
summed picture counts and the largest clock offset. P95 seek time is
the median of the per-process p95 values. Times in ms, memory in MiB.

| Metric | Open stock | Open painter | Covered stock | Covered painter | Clipped stock | Clipped painter |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| CPU % | 29.95 | 27.97 | 25.83 | 32.66 | 27.61 | 26.23 |
| RSS | 170.26 | 165.93 | 169.90 | 165.73 | 170.25 | 166.27 |
| PSS | 159.80 | 155.40 | 159.44 | 155.26 | 159.67 | 155.81 |
| Submitted of 960 | 958 | 959 | 960 | 940 | 953 | 959 |
| Drops | 2 | 1 | 0 | 20 | 7 | 1 |
| Clock offset | 33.00 | 26.50 | 25.87 | 25.16 | 79.00 | 29.26 |
| Largest clock offset | 85.45 | 37.25 | 28.35 | 556.57 | 121.78 | 52.38 |
| First picture | 386.86 | 425.92 | 379.35 | 349.29 | 380.01 | 394.30 |
| Paused CPU % | 0.44 | 0.64 | 0.40 | 0.40 | 0.45 | 0.66 |
| Seek p95 | 52.69 | 59.26 | 51.98 | 50.89 | 51.02 | 48.24 |
| RSS after release | 166.05 | 161.99 | 166.18 | 164.38 | 165.70 | 164.54 |

All 24 packet windows balanced exactly. All 480 paused seeks reached
the requested timestamp. Block two's covered painter trial recorded
46.51% CPU, 556.57 ms offset and all 20 losses in that group. Keep
the trial. The cause of the stall is unknown. Even the three other
covered painter runs used more CPU than their paired stock runs.

## Decision

**Keep stock GPUI.** Painter reduced RSS in all twelve comparisons
but used more CPU in every covered pair. The median paired change
was +6.09 points when covered vs −2.55 points when open. Only two
of four open stock runs delivered every frame below 30%. The median
of 29.95% includes two runs with a missed picture. The open test
also adds a caption and a host layout wrapper compared with E37.
Keep the original unobstructed acceptance test and the target open.

For this opaque top panel, clipping reduced painter CPU in all four
blocks, median −6.43 points, and increased RSS by a median 0.51 MiB.
Stock GPUI used more CPU when clipped in three blocks, median +0.91
points. Layouts within a block ran at different times. Shared-machine
variation limits attribution. Avoid adding clipping wrappers to an
ordinary stock host solely to save CPU. Keep existing scroll clipping,
which also lets a fully hidden player stop painting. An upstream
proposal needs coverage of moving panels, fractional scales and real
GPU overdraw. These data do not support global removal of the depth
test.

## Reproduce

Use a dedicated Xvfb display as above, a writable shader cache,
Python 3.12+, xwininfo, ImageMagick 6, ffprobe, Rust and the system
GStreamer plugins. Run at this experiment's revision.

```bash
set -eu
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
root=$(mktemp -d)
d=experiments/e38-occlusion
python3 scripts/prepare-gpui.py --offline --variant painter "$root/renderer"
mkdir "$root/app"
git archive HEAD | tar -xC "$root/app"
cargo build --offline --locked --release --target-dir "$root/stock" \
    -p gpui-av-lab --example pacing
cargo --config "$root/renderer/gpui-av.toml" build --manifest-path "$root/app/Cargo.toml" \
    --offline --release --target-dir "$root/painter" -p gpui-av-lab --example pacing
a="$root/stock/release/examples/pacing"
b="$root/painter/release/examples/pacing"
python3 -m unittest discover -s "$d"
python3 "$d/pixels.py" "$a" "$b"
python3 "$d/compare.py" "$a" "$b" > "$root/runs.jsonl"
python3 "$d/summary.py" "$root/runs.jsonl"
```

## Credit

Credit Zed Industries, Inc. and GPUI contributors for
[div clipping](https://docs.rs/crate/gpui-pre/0.3.16/source/src/elements/div.rs)
and [window content masks](https://docs.rs/crate/gpui-pre/0.3.16/source/src/window.rs).
The published license matches the [retained Apache-2.0 license](../../patches/LICENSE-APACHE).
[E37](../e37-painter/) records the renderer changes, original notices
and in-scene design credit to Daniel Bohan Zhu's
[gpui-media](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
under the [Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml).
This experiment reuses that patch unchanged. No external sources copied.

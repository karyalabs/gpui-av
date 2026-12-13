# E18 — What does repainting a paused movie cost?

## Question

How much work remains when the decoder stops advancing and the player
keeps drawing the same uploaded texture? Does replacing the controls
with an empty panel explain most of the CPU cost? Can an explicit
texture level reduce the cost of sampling the image?

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB limit, dedicated
Xvfb at 1280×800, software Vulkan via Mesa lavapipe. GStreamer 1.26.2,
GPUI 0.3.16, Rust 1.100.1. No physical GPU, sound card or HDR panel.
Muted, no overlay. Same SHA-256 verified 640×360 H.264/AAC excerpt of
*Big Buck Bunny*, © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
The window is 800×530 and the fitted picture is 800×450. The blank
transport has the same 77 px height and background as the full bar.

Each comparison alternates four pairs AB, BA, AB, BA. Fresh processes
with three seconds of warmup and ten seconds of active playback. CPU
is process time across all threads as a percentage of one core. Xvfb
runs separately and its CPU is recorded in the data. RSS is measured
at the end of each phase. Medians except where indicated.

## Composition probe

The same binary runs with the empty panel and with the full controls.
After normal playback we pause, then measure three five-second phases
with half a second of settling before each.

1. **Idle** lets GPUI sleep normally.
2. **Frozen** asks GPUI to refresh the existing picture 24 times per
   second. This simulates unrelated damage to the window.
3. **Empty** replaces the contents with an empty div while retaining
   the paused player and requesting the same refresh cadence.

The probe asserts a stationary clock and no new video submissions or
drops throughout each paused sample. Deadlines use elapsed time. A
missed tick is skipped instead of adding catch-up work. The driver
rejects runs outside 114–126 root renders per forced phase. Root render
calls measure app work, not physical scanout. This is a whole-window
measurement, including layout, commands, software rasterization and
presentation. Phase order is fixed, paused frames can differ slightly,
and memory stays allocated across phases. Subtracting medians cannot
isolate the exact cost of a shader or widget.

### Results

[Raw runs and medians](profile.jsonl) use `before` for the blank
panel and `after` for full controls. No playback code changed.

| Phase | Blank CPU % | Full CPU % | Blank RSS MiB | Full RSS MiB |
| --- | ---: | ---: | ---: | ---: |
| Playing | 36.18 | 38.35 | 158.72 | 168.40 |
| Paused, idle | 0.50 | 0.52 | 158.84 | 169.33 |
| Paused, forced redraw | 27.47 | 30.17 | 158.98 | 169.43 |
| Empty, forced redraw | 8.22 | 8.70 | 158.97 | 169.41 |

During playback the blank panel delivered 948 submissions and nine
drops in 40 seconds (median 23.75 fps). Full controls delivered 958
with two drops (24.00 fps). One blank run accounted for six drops.
The active difference of 2.17 CPU points includes differences in
frame delivery. The full bar also costs about 9.7 MiB in active RSS
on this host. Test text and glyph atlas residency separately before
assigning memory to a particular widget.

Idle had zero root renders in all eight runs. With full controls, every
forced phase had 120 renders and used 12.57 CPU ms per frozen redraw
versus 3.63 ms empty. With the blank panel, 119–120 renders used 11.50
and 3.43 ms respectively. A frozen player can exceed 30% when the host
refreshes it at video cadence, even with no new picture to upload.
Normal pause stays near half a percent. The next CPU experiments should
focus on image composition and presentation.

## Renderer experiment

GPUI's [image atlas](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_atlas.rs)
allocates a single mip level. The [renderer](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_renderer.rs)
uses linear minification and magnification. Test the same explicit level
zero sampling convention used by GPUI's surface shader in its ordinary
color image shader. The [patch](level.patch) only changes this lookup.
It affects all polychrome sprites and leaves alpha, grayscale, clipping,
filtering, upload and texture lifetime unchanged. The driver uses
continuous full playback and the [E13](../e13-reference/) lifecycle
protocol for both builds. No E10 or E17 changes to GPUI are enabled.

### Results

[Paired lifecycle runs](level.jsonl) use `before` for stock and
`after` for the shader variant. The comparison only changes GPUI.

| Full player | Stock | Explicit level |
| --- | ---: | ---: |
| Active CPU % | 36.21 | 40.48 |
| Active RSS MiB | 170.31 | 171.15 |
| Submitted fps | 23.90 | 23.89 |
| Total submissions / drops in 40 s | 955 / 4 | 956 / 3 |
| Median of maximum clock drift ms | 48.93 | 46.88 |
| First picture ms | 508 | 522 |
| Paused CPU % | 0.56 | 0.52 |
| Median of p95 paused seek to picture ms | 65.79 | 65.42 |
| RSS 500 ms after player release MiB | 165.56 | 166.09 |

**Decision.** Keep stock GPUI. The shader variant used more CPU
in three pairs. The first stock run hit 55.13% CPU and accounted for
three of its four drops. A one-frame difference is weak evidence.
The change failed both CPU and memory goals, so it remains a lab
experiment. No pixel equivalence, hardware performance or GPU memory
claim follows from these software measurements.

## Reproduce

Use Python 3.12+, Git, Cargo, GStreamer and a dedicated Linux display.
Set SERVER_PID to its X server process ID. The renderer helper checks
the archive checksum and uses a fresh local copy. Build the patched
version in an isolated source copy to keep Cargo.lock unchanged.

```sh
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
root=$(mktemp -d)
driver=experiments/e2-gstreamer/frame-pacing/compare.py
cargo build --release --locked -p gpui-av-lab --example pacing --target-dir "$root/stock"
stock="$root/stock/release/examples/pacing"
python3 "$driver" "$stock" "$stock" --composition --x-server-pid "$SERVER_PID"
python3 experiments/e18-composition/prepare.py "$root/renderer"
mkdir "$root/app"
git archive HEAD | tar -x -C "$root/app"
cargo --config "$root/renderer/gpui-av.toml" build --offline --release \
  --manifest-path "$root/app/Cargo.toml" --target-dir "$root/variant" \
  -p gpui-av-lab --example pacing
python3 "$driver" "$stock" "$root/variant/release/examples/pacing" \
  --lifecycle --x-server-pid "$SERVER_PID"
```

## Attribution

The shader change follows the surface implementation in the published
[GPUI shaders](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/shaders.wgsl),
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). The changed source carries
a modification notice. The original license is retained in the private
copy. See [E9](../e9-renderer/) for the earlier renderer comparisons
and [E12](../e12-transport/) for the shared control design credits.

# E9 — Which parts of a video renderer should gpui-av own?

## Decision

Retain stock GPUI as a control while prototyping a different boundary.
Let the host describe the scene and display, let the renderer negotiate
which frames it can consume, and let the decoder produce those frames.
Keep transport, audio, authentication and the playback clock independent
of the presenter. The existing backend/session split is replaceable.

The first upstream experiment worth pursuing is **a reusable video resource
owned by the window renderer**. It should support a packed upload first
and direct plane sampling where practical. Preserve a software fallback.
A second renderer with a full-frame intermediate pass cost more here.
Neither this result nor a lower byte count establishes the winner on a
physical GPU. No changes to the production renderer or GPUI dependencies
are part of this experiment.

## Independent reviews and attribution

The following are design credits for independently written experiments.
No source, shaders, patches or binaries from these four projects are
incorporated. Links pin the revisions inspected. License declarations
describe those repositories, not blanket permission for their dependencies.

### Plays — Alexey Novikov (velocityzen), 2dubs LLC

[MIT](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/LICENSE), Copyright (c) 2026 2dubs LLC. Preserve its copyright
and permission notice if reusing code. Plays changes its own GPUI 0.2.2
[Metal renderer](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/vendor/gpui/src/platform/mac/metal_renderer.rs)
and [shader](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/vendor/gpui/src/platform/mac/shaders.metal). It uses a
half-float extended-sRGB layer, ten-bit bi-planar input and current display
headroom. Its [curve selection](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/crates/hdr/src/profile.rs) and
[highlight roll-off](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/crates/hdr/src/tone.rs) account for the source
peak and available output range. See the [patch inventory](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/vendor/gpui/PLAYS.md).

**Takeaway.** Carry precision and color metadata to the last conversion,
then fit highlights to the screen. Test SDR UI white alongside HDR video.
The PQ probe below was inspired by that distinction. A fork with a second
copy of the scene shaders would make every GPUI upgrade a renderer port.
Neither dynamic metadata support nor Plays' own curves were tested here.

### gpui-media — Daniel Bohan Zhu (zhu0210)

The [manifest](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml) offers GPL-3.0-or-later OR
AGPL-3.0-or-later OR [Apache-2.0](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/LICENSE-APACHE). Its
[Linux implementation](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/linux.rs) selects a VA-API device
matching the window GPU, checks Vulkan external memory and imports
DMA-BUF planes. The [plane renderer](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/planes.rs) converts frames
on the GPU. Its [scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs) uses an image
placeholder and a texture hook. The [vendor notes](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/vendor/README.md)
identify patched wgpu and Windows renderers. macOS can use paint_surface.

**Takeaway.** Matching device, lifetime and scene ordering are essential.
Zero CPU copies can still entail a GPU conversion pass. This inspired
the direct versus intermediate experiments. Avoid a global placeholder
registry. Have GPUI retain an opaque frame lease until its last GPU use,
including cached scene replay. Negotiate import format, modifier, offsets,
strides and synchronization before choosing hardware output. Reject a
device mismatch and renegotiate after device loss.

### Alhazen — Mohamed A. and the alhazen-rs projects

Copyright 2026 Mohamed A. Both [core](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/LICENSE) and
[GPUI](https://github.com/alhazen-rs/alhazen-gpui/blob/d227bd9f80ec631c1aabb3f372037757577f6e2e/LICENSE) are Apache-2.0. Preserve the applicable
[core NOTICE](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/NOTICE) and [widget NOTICE](https://github.com/alhazen-rs/alhazen-gpui/blob/d227bd9f80ec631c1aabb3f372037757577f6e2e/NOTICE) and include
the license if distributing those components. The [frame types](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/src/frame.rs)
separate BGRA, YUV and native buffers. [Output preferences](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/src/output.rs)
guide decode, retaining precision for HDR even when mapping to SDR.
The [GPUI widget](https://github.com/alhazen-rs/alhazen-gpui/blob/d227bd9f80ec631c1aabb3f372037757577f6e2e/src/lib.rs) asks for BGRA because of the constraints
of its target renderer.

**Takeaway.** Negotiate before decoding. Separate storage from transfer
and actual presentation range. This inspired [the executable cases](tests/negotiation.rs).
A format list alone omits device identity, display changes and which
compositing effects a host needs. Adopting an entire decoder stack would
also require proving track, streaming and authenticated source parity.

### Jellybeam for macOS — PacketInspector (packetinspector)

[GPL-3.0-or-later declaration](https://github.com/packetinspector/jellybeam-macos/blob/8a4b0ca0582d6bf18e30e2655a8c5c50c0203540/Cargo.toml) and [license](https://github.com/packetinspector/jellybeam-macos/blob/8a4b0ca0582d6bf18e30e2655a8c5c50c0203540/LICENSE).
The [native video view](https://github.com/packetinspector/jellybeam-macos/blob/8a4b0ca0582d6bf18e30e2655a8c5c50c0203540/crates/app/src/gl_video.rs) places an mpv
OpenGL view behind GPUI and leaves transparent space for video. Its
[EDR policy](https://github.com/packetinspector/jellybeam-macos/blob/8a4b0ca0582d6bf18e30e2655a8c5c50c0203540/crates/app/src/edr.rs) distinguishes potential from
current headroom and reconciles track hints with decoded transfer data.

**Takeaway.** Recompute output on screen and brightness changes, including
while paused. That distinction informed our negotiation tests. A sibling
view may suit a dedicated player window. It needs independent geometry,
visibility and occlusion management in a scrolling chat list. Do not
select it for inline attachments. Keep this a design reference only.
No GPL implementation is linked or copied into the MIT library.

### Upstream versus a separate renderer

Credit to Zed Industries and GPUI contributors for the scene and surface APIs.
The standalone [core](https://github.com/zed-industries/gpui/blob/b0c463b31c2548c3387f92b499a9b180a73968be/crates/gpui/Cargo.toml),
[Apple](https://github.com/zed-industries/gpui/blob/b0c463b31c2548c3387f92b499a9b180a73968be/crates/gpui_platform_apple/Cargo.toml)
and [wgpu](https://github.com/zed-industries/gpui/blob/b0c463b31c2548c3387f92b499a9b180a73968be/crates/gpui_renderer_wgpu/Cargo.toml)
manifests each declare Apache-2.0.

At [standalone GPUI](https://github.com/zed-industries/gpui/blob/b0c463b31c2548c3387f92b499a9b180a73968be/crates/gpui_platform_apple/src/metal_renderer.rs)
the Apple surface path expects full-range 8-bit NV12, with a BGRA8 layer.
The [window API](https://github.com/zed-industries/gpui/blob/b0c463b31c2548c3387f92b499a9b180a73968be/crates/gpui/src/window.rs) and
[wgpu atlas](https://github.com/zed-industries/gpui/blob/b0c463b31c2548c3387f92b499a9b180a73968be/crates/gpui_renderer_wgpu/src/wgpu_atlas.rs) do not
expose gpui-media's external texture hook. This repository uses crates.io
gpui-pre 0.3.16, a separate snapshot. Neither was patched for these runs.

Propose two independently testable changes in [GPUI discussions](https://github.com/zed-industries/gpui/discussions).
First, allow the window renderer to update a scene resource with explicit
ownership and safe fallback. Second, expose display color capabilities
and support tagged 10-bit surfaces with extended output on Apple.
Require ordinary clipping, transforms, opacity, overlay controls, SDR text
and accessibility to survive. A hardware frame can still be SDR, and a
10-bit image can still be shown on an SDR screen.

The negotiation tests assume already validated candidates. A real offer
must include range, matrix, primaries, transfer, chroma location, precision
and mastering metadata when present. Reevaluate on stream or display
changes, drain old GPU leases asynchronously, and ignore stale seek
generations. With no valid offer, request a known SDR conversion or
report unsupported. Never relabel PQ values as display-ready BGRA.

## Measurements

Debian 13 x86-64, Xeon Platinum 8573C, four-core quota, 16 GiB limit,
Mesa software Vulkan (llvmpipe, LLVM 19.1.7), Rust 1.100.1, GStreamer
1.26.2. No /dev/dri, hardware decoder, HDR screen or audio device.
[wgpu](https://github.com/gfx-rs/wgpu) 30.0.2 (MIT OR Apache-2.0),
matching the stock renderer. Release opt-level 2 and 64 codegen units.
Both video tests use the same SHA-256 verified 640×360 24 fps H.264/AAC
*Big Buck Bunny* excerpt, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No media or external player components are distributed.

### Offscreen renderer

[Raw results](renderer.jsonl). Four separate processes per mode, rotating
the order so each occupies each position once. Medians across processes.
Each reads 24 warmup frames and 240 measured frames. CPU is mean process
time per frame across threads. Wall time covers upload, draw, submission
and waiting for GPU completion every frame. RSS is sampled before final
readback. Timing excludes reading the file, decoding, FFmpeg conversion,
GPUI layout, controls and window presentation. This isolates the renderer
and **favors BGRA** by excluding its initial conversion. One opaque
640×360 draw with no scaling. No GPU import or zero-copy claim.

| Input and draw | Bytes uploaded/frame | CPU ms/frame | Wall p50 / p95 ms | RSS MiB | Frames over 41.67 ms / 960 |
| --- | ---: | ---: | ---: | ---: | ---: |
| New BGRA texture and bind group | 921600 | 3.761 | 1.361 / 2.783 | 64.59 | 0 |
| Reuse BGRA texture and bind group | 921600 | 3.415 | 1.229 / 1.686 | 64.53 | 1 |
| NV12 sampled in final draw | 345600 | 4.823 | 1.338 / 2.252 | 64.13 | 0 |
| NV12 to BGRA then draw | 345600 | 8.077 | 2.277 / 3.535 | 65.23 | 0 |

No frames are discarded by this synchronous probe. Budget overruns
are latency observations, not player drops. The last frame of every
process is compared to FFmpeg BGRA. Both packed paths matched exactly.
The NV12 shader uses limited-range BT.601 and nearest chroma for this
fixture only. Mean absolute RGB error was 1.09 levels out of 255 for
both NV12 paths. The test does not validate other matrices or HDR.

The median CPU cost of reuse was 9% lower than fresh allocation, with
overlapping runs. Sampling NV12 directly took 40% less CPU than drawing
via the intermediate texture and transferred 62.5% fewer input bytes
than BGRA. This argues for testing fused conversion on hardware before
adding an extra render pass. A separate renderer that also needs CPU
readback into an ordinary GPUI image would incur another transfer.

### Full stock player — change frame ownership instead?

Compare `27431bd` to the [experimental delta](deferred.patch) on that
revision. Today the GStreamer streaming thread builds an owned GPUI image
for each sample. The candidate transfers one reference to the latest
sample and maps it only if the window selects it. This tests whether
avoiding copies of replaced pictures is worth holding a decoder buffer
and doing the copy on the UI thread. Both paths still upload BGRA.
The delta is a disposable experiment against our own source. It does
not patch GPUI.

[Raw results](full-player.jsonl). Same 800×530 window with an 800×450
picture, live controls, muted playback, stock gpui-pre 0.3.16, normal
image path, no overlay. Four fresh processes per build, AB BA AB BA,
three seconds warmup and ten measured seconds. Medians of player CPU
as a share of one core, end RSS, distinct submissions and reported
drops. Xvfb is sampled separately.

| Copy point | CPU | RSS MiB | fps | Drops / 10 s | CPU including Xvfb |
| --- | ---: | ---: | ---: | ---: | ---: |
| Streaming thread | 37.09% | 187.66 | 23.90 | 1 | 40.04% |
| On demand at paint | 37.85% | 187.07 | 23.90 | 1 | 40.85% |

Reject this change for visible playback. There are few unused frames
to save here. Run ranges overlap and the small RSS difference does
not justify moving work onto the UI thread. A hidden or heavily
occluded player is a different workload. Neither reached 30% CPU.

### HDR to SDR — what disappears when highlights clip?

[Raw results](hdr.jsonl). The [probe](hdr.py) synthesizes a 640×360
neutral PQ staircase, limited 10-bit BT.2020, linearizes at 100 nits
per unit, maps a peak of 10 and encodes 8-bit sRGB. Four fresh processes
per curve, 96 frames each, one filter thread. CPU includes launch, data
conversion and raw file I/O. All output lengths were verified. There is
no playback clock or display in this test. No frames were missing.

| Curve | CPU ms/frame | Peak RSS MiB | 50 nits | 100 | 203 | 400 | 600 | 800 | 1000 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Clip | 4.48 | 52.05 | 188 | 255 | 255 | 255 | 255 | 255 | 255 |
| Reinhard | 4.45 | 50.46 | 163 | 196 | 223 | 241 | 248 | 252 | 255 |
| Hable | 4.85 | 52.41 | 117 | 152 | 189 | 222 | 239 | 248 | 255 |

All six patches from 100 through 1000 nits became identical under clipping.
Both curves retained their ordering with different midtone brightness.
Use a verified tone mapper for SDR fallback and retain the original
precision until that step. This fixture cannot choose the most natural
curve, evaluate saturated colors or verify real HDR, HLG or Dolby Vision.

The probe invokes the host FFmpeg 7.1.5 CLI (this build reports GPL-2.0-or-later
via `ffmpeg -L`). Credit to the FFmpeg developers, Vittorio Giovara for
[tonemap](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavfilter/vf_tonemap.c)
and Paul B Mahol and Victoria Zhislina, Intel, for
[zscale](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavfilter/vf_zscale.c).
Both filter files declare LGPL-2.1-or-later. No FFmpeg code is included.

## Reproduce on Linux

Run from the repository root with FFmpeg including zscale, GStreamer,
Xvfb, a Vulkan driver, Python 3 and the repository's Rust toolchain.
Use a free display number. The probe has an isolated Cargo workspace.
Its dependencies do not enter the player.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
probe=experiments/e9-renderer
cargo build --locked --release --manifest-path "$probe/Cargo.toml" --target-dir target
cargo test --locked --release --manifest-path "$probe/Cargo.toml" --target-dir target
python3 "$probe/compare.py" target/release/renderer-probe
python3 "$probe/hdr.py"

work=$(mktemp -d)
git archive 27431bd | tar -x -C "$work"
(cd "$work" && cargo build --release --locked --target-dir target -p gpui-av-lab --example pacing)
cp "$work/target/release/examples/pacing" "$work/eager"
(cd "$work" && git apply -) < "$probe/deferred.patch"
(cd "$work" && cargo build --release --locked --target-dir target -p gpui-av-lab --example pacing)
export DISPLAY=:97
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp &
server=$!
trap 'kill "$server"' EXIT
sleep 1
python3 experiments/e2-gstreamer/frame-pacing/compare.py "$work/eager" \
  "$work/target/release/examples/pacing" --controls --x-server-pid "$server"
```

## What would change the decision?

On a physical Vulkan system, compare the same full window using stock
images, persistent uploads, imported planes and an intermediate pass.
Record GPU time and allocation peaks, CPU, RSS, drops, seek latency,
audio drift, and pixel checks through scrolling, overlap and device loss.
Also test 1080p60 and 4K. On an HDR Mac compare native playback to a
composited half-float surface with the same tagged PQ and HLG material.
Measure current headroom as brightness changes, check SDR reference
white and subtitles, then move the paused window onto an SDR display.
Only promote a path that preserves color, audio sync and composition and
wins repeatedly at equivalent delivered frame rates.

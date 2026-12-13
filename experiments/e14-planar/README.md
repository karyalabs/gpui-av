# E14 — Can we postpone color conversion until a picture is needed?

The default GStreamer path converts to BGRA before the sink decides whether
a frame is late. It does that even when the video element is unmounted.
For a 640×360 frame that's 921,600 bytes instead of 345,600 for I420.
The experimental `planar` feature accepts I420 at the clocked sink,
keeps one sample when unmounted and converts directly into the image
allocation on demand. GPUI still uploads a packed image. This saves a
copy when visible and can avoid conversion entirely when hidden.

Limit the experiment to local SD AVC on 64-bit Linux. Keep BGRA available
for negotiation and use it when converter symbols are missing or the
container signals unsupported color. Only request progressive limited
BT.601 or BT.709 I420. Upstream elements can still transform formats
during negotiation. This is an SDR CPU experiment. It has no HDR output,
GPU import or audio changes.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, GStreamer 1.26.2,
Rust 1.100.1, GPUI 0.3.16, Xvfb 1280×800, lavapipe software Vulkan,
no sound device or hardware GPU. Same SHA-256 verified *Big Buck Bunny*
excerpt as [E13](../e13-reference/), © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), 640×360
H.264/AAC at 24000/1001 fps. Full 800×530 player with controls, no
overlay. Fresh processes in AB, BA, AB, BA order. Three seconds warmup
and ten measured per run. Medians except total sink and replacement
drops over 40 seconds per build. CPU counts the player process with
100% per core. RSS is a point sample, excluding external services.
The hidden run has a playing decoder and no mounted video element.

From the repository root on Linux with the same GStreamer plugins as E13,
use a writable cache and save each binary before rebuilding.

```sh
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
out=$(mktemp -d)
cargo build --locked --release -p gpui-av-lab --example pacing --example backend
cp target/release/examples/{pacing,backend} "$out/"
cargo build --locked --release -p gpui-av-lab -p gpui-av-gstreamer \
  --features gpui-av-gstreamer/planar --example pacing --example backend
python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$out/pacing" target/release/examples/pacing --lifecycle
python3 experiments/e11-backend/compare.py "$out/backend" target/release/examples/backend
bash experiments/e14-planar/pixels.sh
```

Add `--x-server-pid PID` to sample a dedicated X server separately.
Check `GST_DEBUG=appsink:5` for negotiated I420 outside timed runs.

## Results

[Visible runs](direct-visible.jsonl) compare 972522f with the direct
GStreamer prototype before feature gating, boxing the converter and
adding the container guard. The sample uses the same I420 path.

| Full player | Default | Direct |
| --- | ---: | ---: |
| CPU | 37.96% | 36.62% |
| RSS | 170.27 MiB | 169.35 MiB |
| Frames/s | 23.90 | 23.95 |
| Total drops | 9 | 2 |
| Worst observed clock offset | 37.42 ms | 28.44 ms |
| First picture | 354.75 ms | 370.13 ms |
| Paused CPU | 0.48% | 0.74% |
| Paused seek p95 across 20 seeks per run | 55.82 ms | 63.11 ms |
| RSS after releasing player | 165.27 MiB | 162.48 MiB |

CPU improved in three of four pairs. Seven baseline drops occurred in
one run. The improvement is small relative to the variation.

[Hidden runs](direct-hidden.jsonl) used 5.10% vs 4.30% CPU and
66.32 vs 64.12 MiB RSS. Both created zero images. Only two CPU pairs
favored the prototype. A hidden sink has no displayed frames to count.
Playback reached Playing in 155.20 vs 171.73 ms.

The final feature matched GStreamer's single-threaded videoconvert
byte for byte on 128 decoded frames plus six 319×181 test frames each
for BT.601 and BT.709. The test splits a common raw stream, compares
every output byte and checks for trailing partial or missing frames.
It tests conversion in isolation, not display color management.

A separate discarded probe on 4830852 used libyuv I420ToARGB and
H420ToARGB on little-endian tightly packed planes. [Visible](libyuv-visible.jsonl)
CPU went from 36.62% to 35.94%, RSS from 193.68 to 191.00 MiB and
fps from 23.80 to 23.60. Drops increased from 6 to 17.
[Hidden](libyuv-hidden.jsonl) CPU went from 7.98% to 3.88% and RSS
from 65.74 to 65.05 MiB. Package queries overlapped the initial pair.
The cache environment differed from the direct series. Compare only
within each series. Reject this path due to frame loss, layout assumptions
and unverified pixel equivalence.

## Credit and licensing

The design follows Daniel Bohan Zhu's [gpui-media plane rendering](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/planes.rs)
(Apache-2.0 option) in keeping planes until presentation, and Mohamed A.'s
[Alhazen output preferences](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/src/output.rs)
(Apache-2.0, Copyright 2026 Mohamed A.) in negotiating a fallback.
See [E9](../e9-renderer/) for their licenses and notices and the separate
HDR investigations of Alexey Novikov / 2dubs LLC's Plays (MIT) and
PacketInspector's Jellybeam (GPL-3.0-or-later). No external renderer
code was incorporated.

GStreamer 1.26.2 public ABI references under LGPL-2.0-or-later include
[video-info.h](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/video/video-info.h)
and [video-frame.h](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/video/video-frame.h)
(Copyright © 2011 Wim Taymans), [video-converter.h](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/video/video-converter.h)
(Copyright © 2014 Wim Taymans) and [video-converter.c](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/video/video-converter.c)
(Copyright © 2010 David Schleef and Sebastian Dröge).
The rejected probe called system [libyuv](https://chromium.googlesource.com/libyuv/libyuv/+/refs/heads/main/source/convert_argb.cc)
(Debian libyuv0 0.0.1904.20250204-1, Copyright 2011 The LibYuv Project Authors,
[BSD-3-Clause](https://chromium.googlesource.com/libyuv/libyuv/+/refs/heads/main/LICENSE)).
No third-party binaries or media are bundled.

## GPUI patch and next steps

[Four more pairs](reuse.jsonl) used the final feature in both builds.
The release remount test confirmed I420 negotiation and resuming from
pause. For the second build apply the [E10 patch](../../patches/README.md)
in a fresh checkout with the same feature flags, save the pacing binary
and compare with `--controls` instead of `--lifecycle`. See the
[original experiment](../e10-texture-reuse/) for attribution and scope.

| Full player with planar | Stock GPUI | Texture reuse |
| --- | ---: | ---: |
| CPU | 38.43% | 37.51% |
| RSS | 168.38 MiB | 169.32 MiB |
| Frames/s | 23.90 | 23.90 |
| Total drops | 6 | 4 |

The patch won CPU in three pairs and lost by 6.95 points in the other.
Keep both experiments optional. Before proposing an upstream change,
compare native plane import against CPU conversion on a real GPU,
including decoder pool pressure when the latest frame is held offscreen.
Measure the UI thread cost of preparing a paused picture on remount.

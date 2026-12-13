# E2 follow-up — a native X11 video window

## Question

Can an embedded player avoid redrawing the whole GPUI scene at video
rate on a software renderer? How much work moves to the X server?

## Setup

Debian 13, x86-64 Intel Xeon Platinum 8573C with a four-core quota,
16 GiB memory limit, Xvfb 1280×800×24, Mesa lavapipe (software Vulkan),
GStreamer 1.26.2 and gpui-pre 0.3.12. No physical GPU or audio device.
Both runs use the same SHA-256 checked 640×360 H.264/AAC excerpt of
*Big Buck Bunny*, © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

In a baseline thread sample, llvmpipe workers consumed about 20% of
one CPU core out of 36% for the player process. A native child window
lets GStreamer hand the same BGRA pictures to X11 without waking GPUI's
renderer every frame. This still copies pixels. The child uses an empty
input shape and a background pixmap so clicks reach the parent and
a paused picture survives exposure. X Render handles scaling and cropping.

For the main comparison, use the [frame pacing setup](../frame-pacing/)
with a dedicated X server. The baseline is `76a02f4` with only the example
instrumentation copied in. Omit the new builder call there. The second
build requests the overlay and the script rejects silent fallback.
Each process warms up for 3 seconds, then samples 10 seconds. Four pairs
run in AB, BA, AB, BA order without concurrent builds. Both builds use
muted playback and the same 640×360 view without controls.

```sh
scripts/fetch-real-clips.sh --sample
base=$(mktemp -d)
git archive 76a02f4 | tar -x -C "$base"
sed '/\.prefer_native_overlay(self.overlay)/d' lab/examples/pacing.rs > "$base/lab/examples/pacing.rs"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
(cd "$base" && cargo build --locked --release --target-dir target -p gpui-av-lab --example pacing)
cargo build --locked --release --target-dir target -p gpui-av-lab --example pacing \
  -p gpui-av-player --example player
export DISPLAY=:97
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp &
server=$!
trap 'kill "$server"' EXIT
sleep 1
python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$base/target/release/examples/pacing" target/release/examples/pacing \
  --overlay --x-server-pid "$server"
python3 experiments/e2-gstreamer/x11-overlay/controls.py target/release/examples/player "$server"
```

One hundred percent CPU means one core. The server column uses the
change in Xvfb user and system ticks from Linux `/proc` during the same
sample. Combined CPU is computed within each run before taking medians.
RSS covers the player process. Presented counts pictures taken by the
session, not monitor scanouts. A zero render count means the GPUI host
did not redraw during steady playback. The child still presented frames.

## Results

| Run | Player CPU % | X server % | Combined % | Host renders/s | Video fps | Drops | Player RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 image | 41.7 | 3.0 | 44.7 | 23.80 | 23.80 | 2 | 178.8 |
| 2 overlay | 13.5 | 3.4 | 16.9 | 0.00 | 24.00 | 0 | 162.0 |
| 3 overlay | 12.2 | 2.8 | 15.0 | 0.00 | 24.00 | 0 | 161.2 |
| 4 image | 32.8 | 1.5 | 34.3 | 23.70 | 23.70 | 2 | 178.7 |
| 5 image | 35.8 | 2.6 | 38.4 | 24.00 | 24.00 | 0 | 177.1 |
| 6 overlay | 10.4 | 2.7 | 13.1 | 0.00 | 24.10 | 0 | 160.6 |
| 7 overlay | 8.7 | 2.4 | 11.1 | 0.00 | 24.00 | 0 | 161.7 |
| 8 image | 35.5 | 1.9 | 37.4 | 23.29 | 23.29 | 7 | 178.5 |
| **before median** | 35.7 | 2.2 | 37.9 | 23.75 | 23.75 | 2 | 178.6 |
| **after median** | 11.3 | 2.7 | 14.1 | 0.00 | 24.00 | 0 | 161.5 |

Median player CPU fell 68.3%. Xvfb took more CPU with the native child.
The median of player and Xvfb CPU together fell 62.9%.
See the [raw measurements](pacing.jsonl) for precise values.

After a paused seek in the standalone player, the 640×360 picture from
the native path matched the GPUI screenshot pixel for pixel. Bilinear
scaling can differ between X Render and GPUI. The player responded to
a click on the picture, a timeline drag and a resize while paused.
The native test checks cropped pixels and an empty input shape.

## Full player with controls

The second comparison runs the new standalone example twice per mode,
in AB, BA order, using the same binary with and without `--overlay`.
The 800×530 window includes the timeline and controls, with the picture
scaled to 800×450. The example uses its default audio settings. The
[driver](controls.py) needs xwininfo and ImageMagick. It waits 4 seconds
before sampling Linux process ticks for 10 seconds. It verifies the
expected window geometry and a change in the video region. This CPU
check does not count drops. See [raw runs](controls.jsonl).

| Presenter | Player CPU % | X server % | Combined % |
| --- | ---: | ---: | ---: |
| image | 111.9 | 2.8 | 114.7 |
| overlay | 26.5 | 5.6 | 32.1 |
| overlay | 26.9 | 7.2 | 34.1 |
| image | 111.2 | 4.0 | 115.2 |

Median player CPU went from 111.5% to 26.7%. Including Xvfb, median CPU
went from 114.9% to 33.1%. This short check tests one software display
and one resolution. It does not predict hardware GPU, Wayland or remote
display performance. The X11 option is for opaque rectangular players.
An ordinary GPUI image still works for layered scenes, rounded corners
and host-drawn captions. The measured costs exclude audio hardware.

## Next

Compare the image and child paths on hardware Vulkan. Check a real
compositor and large frames before selecting a default. Hosts still
need to opt in because native children cover GPUI content.

## Follow-up — avoid redundant background painting

When the controls are enabled, does it matter that the background for
the toolbar also covers the entire area behind the opaque picture panel?
Moving that fill to just the toolbar gives these [measurements](standard.jsonl).
Both binaries use the standard image presenter with overlays disabled.
The same 800×530 player, input file, machine and sample interval as above
were used for four pairs. This compares the player at `3fb8f99` with
the one background change. The standalone driver samples process CPU.
Only the pacing harness above collects dropped frames and memory.
At the same paused seek position, comparing full window captures with
ImageMagick found zero changed pixels.

| Run | Player CPU % | X server % | Combined % |
| --- | ---: | ---: | ---: |
| 1 before | 121.3 | 5.0 | 126.3 |
| 2 after | 89.6 | 3.7 | 93.3 |
| 3 after | 88.4 | 3.1 | 91.5 |
| 4 before | 113.7 | 2.9 | 116.6 |
| 5 before | 113.5 | 3.0 | 116.5 |
| 6 after | 84.2 | 2.8 | 87.0 |
| 7 after | 78.9 | 2.7 | 81.6 |
| 8 before | 112.5 | 3.0 | 115.5 |

Median player CPU went from 113.6% to 86.3% of one core, a
24.0% reduction. Median CPU including Xvfb went from
116.5% to 89.2%. This applies to software Vulkan on this host.

To reproduce with the same settings and dedicated Xvfb as above, build
the example at both revisions, then run the driver from the new checkout.

```sh
old=$(mktemp -d)
git archive 3fb8f99 | tar -x -C "$old"
(cd "$old" && cargo build --locked --release --target-dir target -p gpui-av-player --example player)
cargo build --locked --release --target-dir target -p gpui-av-player --example player
python3 experiments/e2-gstreamer/x11-overlay/controls.py \
  "$old/target/release/examples/player" "$server" --after target/release/examples/player
```

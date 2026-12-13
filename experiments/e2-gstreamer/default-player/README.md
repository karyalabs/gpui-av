# E2 — cost of the default embedded player

## Question

Can the full GPUI player spend less CPU time painting and hold fewer
decoded pictures while retaining normal clipping, captions and input?

## Changes

The old picture panel painted a solid rectangle under every video
frame. PlayerView now paints just the letterbox or pillarbox bars using
the same fitted bounds as the image. Before dimensions arrive it fills
the whole panel. The custom video element exposes this as
`letterbox_color`. Transparent pixels inside the picture show the
parent. Give the parent a background for an opaque backdrop.

The local MP4 metadata scan already reads the first visual sample entry
to recover full-range colour. It now also returns format and dimensions.
For H.264 at most 720×576 pixels in area, the GStreamer backend limits
the libav software decoder to one thread before negotiation. The
baseline used five frame workers here. Each worker holds its own decode
state and extra pictures. Unknown sizes, other formats, hardware
decoders, larger frames and remote streams keep their decoder defaults.
This is a tradeoff for small pictures where a single worker keeps up.
Check high frame rates on slower hardware separately.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB memory limit,
Mesa lavapipe software Vulkan, GPUI 0.3.12, GStreamer 1.26.2, Rust 1.99.1.
The [pacing driver](../frame-pacing/compare.py) checks the SHA-256 of
the same 640×360 H.264/AAC excerpt of *Big Buck Bunny*, © Blender
Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Both builds use the standard GPUI image path in an 800×530 PlayerView
with controls. No native overlay. Both play muted. Run order AB, BA, AB,
BA. A fresh process warms up for three seconds before a ten-second sample.
Each row measures process CPU relative to one core, end-of-sample
resident memory of the whole process, distinct pictures submitted to
GPUI per second and reported drops. The X server is sampled separately.
No concurrent compilation. No physical GPU or audio device.

The baseline is `fe651fb` with the new lab harness only. To reproduce
with separate build directories and an otherwise idle display, run

```sh
scripts/fetch-real-clips.sh --sample
base=$(mktemp -d)
git archive fe651fb | tar -x -C "$base"
cp lab/examples/pacing.rs "$base/lab/examples/"
cp lab/Cargo.toml "$base/lab/"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
(cd "$base" && cargo build --release --target-dir target -p gpui-av-lab --example pacing)
cargo build --release --locked --target-dir target -p gpui-av-lab --example pacing
export DISPLAY=:97
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp &
server=$!
trap 'kill "$server"' EXIT
sleep 1
python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$base/target/release/examples/pacing" target/release/examples/pacing \
  --controls --x-server-pid "$server"
```

## Results

| Build | CPU % | RSS MiB | Video fps | Drops | CPU with Xvfb % |
| --- | ---: | ---: | ---: | ---: | ---: |
| before 1 | 105.0 | 195.4 | 22.30 | 17 | 111.7 |
| after 2 | 58.6 | 185.5 | 23.40 | 6 | 62.5 |
| after 3 | 61.4 | 186.4 | 23.60 | 4 | 64.6 |
| before 4 | 91.3 | 193.0 | 23.90 | 1 | 93.8 |
| before 5 | 91.0 | 195.5 | 24.00 | 0 | 94.4 |
| after 6 | 60.9 | 186.0 | 24.00 | 0 | 64.3 |
| after 7 | 64.1 | 184.6 | 23.70 | 3 | 66.9 |
| before 8 | 90.0 | 195.9 | 23.90 | 1 | 93.6 |
| **before median** | 91.1 | 195.5 | 23.90 | 1 | 94.1 |
| **after median** | 61.1 | 185.8 | 23.65 | 3.5 | 64.4 |

Median CPU fell 32.9% and median RSS fell 9.7 MiB
(5.0%). These are the combined changes on one software renderer.
Drop counts varied across the short runs. The benchmark measures
submission to GPUI, not physical scanout. See [raw samples](runs.jsonl).

# E2 follow-up — drawing when GStreamer delivers a picture

## Question

How much work does an embedded GPUI video do between pictures? Can the
clocked appsink wake just the view showing the video and still deliver
paused seeks?

## Setup

Debian 13 x86-64, Intel Xeon Platinum 8573C, four-core CPU quota, 16 GiB
memory limit. Xvfb at 1280×800×24 with Mesa lavapipe (software Vulkan),
GStreamer 1.26.2, gpui-pre 0.3.12, Rust 1.99.1. The input was the same
local 640×360 H.264/AAC excerpt of *Big Buck Bunny* by the Blender
Foundation ([CC BY 3.0](https://creativecommons.org/licenses/by/3.0/))
used for the timeline in #55. The comparison script checks its SHA-256.

The pacing example uses the platform fallback, a 640×360 GPUI view,
the stock BGRA image presenter and muted playback. No stats panel, clock
timer, frame throttling for inactive windows or UI animation. Each fresh
process warms up for three seconds, then samples for ten seconds. The
script runs four pairs in AB, BA, AB, BA order. Compare medians across
the four runs of each binary. A CPU value of 100% means one core. RSS is
the whole process at the end of the sample. Renders count calls to the
view's render method. Presented frames count distinct pictures taken by
the session for painting, not physical display scanouts.

To reproduce from this revision on a Linux desktop with GStreamer and
the GPUI build dependencies, copy the same example into the baseline.
Build both on the same machine and run with other builds stopped.

```sh
scripts/fetch-real-clips.sh --sample
base=$(mktemp -d)
git archive 007e149 | tar -x -C "$base"
mkdir -p "$base/lab/examples"
cp lab/examples/pacing.rs "$base/lab/examples/"
export CARGO_PROFILE_DEV_DEBUG=0
(cd "$base" && cargo build --locked -p gpui-av-lab --example pacing)
cargo build --locked -p gpui-av-lab --example pacing
python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$base/target/debug/examples/pacing" target/debug/examples/pacing
```

## Result

Development profile with debug symbols disabled. Baseline `007e149` and
the new frame delivery path used the same harness. Numbers after the
build name indicate run order. No concurrent builds ran during sampling.

| Build | CPU, % of one core | View renders/s | Video fps | Presented | Dropped | RSS, MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| before 1 | 118.8 | 52.97 | 22.69 | 227 | 10 | 222.3 |
| after 2 | 72.6 | 22.40 | 22.40 | 224 | 15 | 207.0 |
| after 3 | 55.5 | 23.80 | 23.80 | 238 | 2 | 208.8 |
| before 4 | 98.2 | 59.67 | 24.01 | 241 | 0 | 222.0 |
| before 5 | 103.5 | 57.99 | 23.30 | 233 | 7 | 222.1 |
| after 6 | 54.8 | 23.80 | 23.80 | 238 | 2 | 208.3 |
| after 7 | 48.9 | 23.90 | 23.90 | 239 | 1 | 208.0 |
| before 8 | 94.2 | 59.20 | 23.70 | 237 | 3 | 222.2 |
| **before median** | 100.9 | 58.60 | 23.50 | 235 | 5 | 222.2 |
| **after median** | 55.1 | 23.80 | 23.80 | 238 | 2 | 208.2 |

Median process CPU fell 45.4% and view renders fell 59.4%. Each measured
render in the new build picked up a distinct picture. This compares the
combined wakeup and atlas changes. The drop counts vary, including one
new run with 15 drops, so this is evidence of less CPU work. Smoothness
varies across runs. These software renderer results do not
predict savings on a GPU.

## Next

Measure on hardware Vulkan and with the experimental NV12 presenter.
Those paths have different upload and presentation costs. The lab also
redraws its stats periodically, so its window rate can exceed the video's.

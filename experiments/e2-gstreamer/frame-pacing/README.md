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

## Optimized builds

We repeated the same eight runs with Cargo's release profile, optimization
level 2 and 64 codegen units. The two binaries use the same example,
sample, display, renderer and measurement windows as above. The baseline
was `007e149`. The second binary was built from `0a35244`, which includes
#56. The optional control view added in #57 is absent from the harness.
These measurements cover an embedded video, without the cost of controls.

To reproduce from the repository root, use a fresh directory for each
revision and build with identical settings. Run on a desktop with the
same sample downloaded as above.

```sh
base=$(mktemp -d)
after=$(mktemp -d)
git archive 007e149 | tar -x -C "$base"
git archive 0a35244 | tar -x -C "$after"
mkdir -p "$base/lab/examples"
cp "$after/lab/examples/pacing.rs" "$base/lab/examples/"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
for dir in "$base" "$after"; do
  (cd "$dir" && cargo build --locked --release --target-dir target \
    -p gpui-av-lab --example pacing)
done
python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$base/target/release/examples/pacing" "$after/target/release/examples/pacing"
```

| Build | CPU, % of one core | View renders/s | Video fps | Presented | Dropped | RSS, MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| before 1 | 92.6 | 58.80 | 23.70 | 237 | 2 | 192.9 |
| after 2 | 48.2 | 23.90 | 23.90 | 239 | 0 | 178.6 |
| after 3 | 44.4 | 23.80 | 23.80 | 238 | 1 | 178.2 |
| before 4 | 88.6 | 60.70 | 23.80 | 238 | 2 | 192.4 |
| before 5 | 84.7 | 60.69 | 23.90 | 239 | 2 | 192.3 |
| after 6 | 44.2 | 23.90 | 23.90 | 239 | 1 | 178.6 |
| after 7 | 45.9 | 23.70 | 23.70 | 237 | 2 | 178.0 |
| before 8 | 90.2 | 60.30 | 23.90 | 239 | 1 | 192.8 |
| **before median** | 89.4 | 60.49 | 23.85 | 238.5 | 2 | 192.6 |
| **after median** | 45.2 | 23.85 | 23.85 | 238.5 | 1 | 178.4 |

Median CPU fell 49.5% and view renders fell 60.6%. Both builds
presented a median of 23.85 pictures per second. Dropped frames
ranged from one to two before and zero to two after. The small
difference in drops needs a longer test to establish a trend.
These results apply to software Vulkan on this Linux host.

Raw comparison output includes exact elapsed times and unrounded
measurements for [development](dev.jsonl) and [release](release.jsonl).

## Next

Measure on hardware Vulkan and with the experimental NV12 presenter.
Those paths have different upload and presentation costs. The lab also
redraws its stats periodically, so its window rate can exceed the video's.

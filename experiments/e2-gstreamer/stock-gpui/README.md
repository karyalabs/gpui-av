# Default playback on stock GPUI

## Questions

What changes for a full player when moving from the previous release build
to stock GPUI 0.3.16? How much does the control bar contribute when the
picture size and window size stay fixed?

## Setup

Linux x86-64, Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB
memory limit, GStreamer 1.26.2, Mesa lavapipe software Vulkan and a
dedicated Xvfb display. Both use wgpu 30.0.2 and the normal GPUI image
presenter. The native overlay is disabled. No physical GPU or audio device.

The [comparison driver](../frame-pacing/compare.py) verifies the SHA-256 of
the same local 640×360 H.264/AAC excerpt of *Big Buck Bunny*, © Blender
Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
All runs play muted. The 800×530 window contains an 800×450 picture.
Each comparison starts eight fresh processes in AB, BA, AB, BA order,
with three seconds of warmup and ten seconds of sampling in each.
Compilation finishes before measurements start.

1. Full player before and after. The old build uses GPUI 0.3.12 and Rust
   1.99.1. Its two Git patches affected Apple targets only. The new build
   uses GPUI 0.3.16 from crates.io and Rust 1.100.1. This measures the
   whole upgrade. It cannot isolate the compiler, a specific dependency,
   or the impact of removing the macOS patches.
2. The same new executable with an empty bar and with the full player.
   The blank panel reserves the same 77 pixels and keeps the same
   background fill. The difference estimates the extra cost of the
   controls and their enclosing view on this clip. It includes layout,
   event handling and drawing. It does not measure individual buttons.

CPU is process time as a percentage of one logical core. Combined CPU
adds Xvfb per run before taking the median. RSS is the process's resident
memory at the end of each sample. FPS counts distinct pictures submitted
to GPUI. Drops are reported over ten seconds. Software rendering and short
runs limit what can be inferred about hardware-accelerated desktops.

## Reproduce

From this checkout with both pinned Rust toolchains installed, run

```sh
scripts/fetch-real-clips.sh --sample
old=$(mktemp -d)
git archive 1c0f342 | tar -x -C "$old"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
(cd "$old" && cargo build --locked --release --target-dir target -p gpui-av-lab --example pacing)
cargo build --locked --release --target-dir target -p gpui-av-lab --example pacing
export DISPLAY=:97
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp &
server=$!
trap 'kill "$server"' EXIT
sleep 1
driver=experiments/e2-gstreamer/frame-pacing/compare.py
binary=target/release/examples/pacing
python3 "$driver" "$old/$binary" "$binary" --controls --x-server-pid "$server"
python3 "$driver" "$binary" "$binary" --isolate-controls --x-server-pid "$server"
```

## Results

| Comparison | CPU (% core) | CPU incl. Xvfb (%) | RSS (MiB) | Video FPS | Drops / 10s |
|---|---:|---:|---:|---:|---:|
| 0.3.12 full player | 54.4 | 57.2 | 185.5 | 23.95 | 0.5 |
| 0.3.16 full player | 41.2 | 43.6 | 185.8 | 23.75 | 1.5 |
| 0.3.16 empty bar | 36.0 | 38.6 | 180.4 | 23.95 | 0.5 |
| 0.3.16 live controls | 40.7 | 43.9 | 187.1 | 23.70 | 2.5 |

The two pairs of rows are medians from separate comparisons. On this
host the full player used 24.2% less CPU after the upgrade. Memory
changed by +0.3 MiB and median drops increased by one per ten seconds.

The second comparison estimates 4.7 percentage points of one core and
6.6 MiB for live controls over the blank panel, using unrounded medians.
In the slowest pair both runs fell below 23 fps, and the live player
reported 12 drops. All samples are included. Treat this as a workload
estimate for this renderer, not a universal cost per control.

Raw samples and medians for the [upgrade](versions.jsonl) and
[control bar](controls.jsonl).

# E57 — How much work does software rasterization add?

[E56](../e56-handoff/) found both very short and long waits for
pending frames. Does reducing Mesa software renderer parallelism
reduce CPU use and time waiting for a CPU while maintaining delivery?
Repeat the [E2 worker experiment](../e2-gstreamer/stock-conversion/)
with live sound, per-stage losses and scheduler counters.

## Setup

Debian 13, Xeon Platinum 8573C, five logical CPUs visible, four-core
quota, 16 GiB, Mesa 25.0.7 lavapipe, Xvfb at 1280×800 and 1×.
GStreamer 1.26.2, Rust 1.100.1, GPUI 0.3.16. Same release executable
(E55, unchanged through d94ef4d), stock image presenter, no overlay,
full 800×530 controls and monitored PulseAudio output. No hardware GPU,
physical display or speakers. Verified 640×360 H.264/AAC MP4 at 24 fps.
Three seconds warmup, ten active, two paused and twenty paused seeks.
Use two series of four fresh pairs in ABBA ABBA order. A inherits Mesa
defaults. B requests one raster worker per pool via `LP_NUM_THREADS=1`.
The library does not set this process-wide option.

The [E43 monitor](../e43-audio/) reads Linux thread statistics twice,
about four and twelve seconds after launch. This shorter window
overlaps active playback. It does not match the ten-second player
window exactly. The first series took snapshots immediately before
each process CPU read, the repeat brackets both reads with snapshots.
Thread data is external to the player. No per-frame instrumentation.

Each scheduler entry stores matched thread count, CPU ns, runnable
wait ns and timeslices, summed by thread name for IDs present with
the same name at both ends. The process leader is labeled foreground.
Worker wait can overlap across threads. It excludes sleeping and
waiting on locks and cannot identify the cause of a particular lost
frame. Use process CPU for total cost because short-lived threads
may be missing from the breakdown.

## Reproduce

Follow [E43](../e43-audio/) for audio dependencies, use an idle Xvfb
display and point VK_DRIVER_FILES at Mesa's lavapipe ICD. Run from
the repository root.

```bash
set -eu
unset LP_NUM_THREADS
bash scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export GSETTINGS_BACKEND=memory GPUI_AV_GSTREAMER_STATS=1
cargo build --release --locked -p gpui-av-lab --example pacing
d=$(mktemp -d)
e=experiments/e57-workers
for run in initial repeat; do
    python3 "$e/workers.py" target/release/examples/pacing > "$d/$run.jsonl"
done
python3 "$e/report.py" "$d/initial.jsonl" "$d/repeat.jsonl"
LP_NUM_THREADS=1 python3 experiments/e43-audio/measure.py target/release/examples/pacing --video > "$d/reference.jsonl"
python3 experiments/e44-sound/report.py "$d/reference.jsonl"
python3 -m unittest discover -s "$e"
python3 -m unittest discover -s experiments/e43-audio
```

## Results

All eight pairs matched in the [first](initial.jsonl) and
[repeat](repeat.jsonl) series. Values are medians except counts.
The last column takes the median of within-pair differences.

| Full player | Default | One worker per pool | Paired change |
| --- | ---: | ---: | ---: |
| Active CPU % of one core | 36.47 | 29.06 | −8.01 |
| RSS MiB | 167.07 | 166.84 | −0.16 |
| First picture ms | 438.02 | 414.64 | −11.34 |
| Paused CPU % | 0.563 | 0.496 | −0.106 |
| Seek p95 ms | 64.33 | 64.23 | +2.01 |
| Peak picture clock difference ms | 43.94 | 36.67 | −11.91 |
| RSS after release MiB | 162.40 | 162.16 | −0.16 |
| Submitted / intervals | 1908/1920 | 1915/1919 | |
| Replacements | 10 | 4 | |
| Orientation losses | 2 | 0 | |

CPU fell in all eight pairs. Default → one worker went from 36.47%
to 28.95% initially and 37.86% to 30.04% in the repeat. Seven
single-worker runs were below 31%, three with no losses. RSS fell
in five pairs and seek p95 rose in six. All 320 seeks were exact.
The monitored soundtrack offset changed by at most one sample.
One interval fewer in the candidate follows from packet timestamps
at the measurement boundaries. There are no unexplained intervals.

| Thread group | CPU ms default → one | Runnable wait ms default → one | Timeslices default → one |
| --- | ---: | ---: | ---: |
| LLVMpipe (10 → 2 threads) | 1693.74 → 1232.30 | 401.86 → 8.39 | 5235.5 → 246 |
| Foreground | 354.82 → 331.12 | 27.81 → 19.87 | 1878.5 → 1733 |
| Video queue | 174.21 → 144.92 | 10.90 → 3.75 | 213.5 → 224.5 |
| Swapchain queue | 258.36 → 236.31 | 18.89 → 10.34 | 704 → 677 |

The largest difference was in software rasterization. The 461 ms
reduction in worker CPU over about eight seconds corresponds to
roughly 5.8 percentage points of one core. Do not add the reduction
in runnable wait to CPU savings. CPU usage excludes that wait.

Keep Mesa defaults for published stock baselines. A dedicated
software-rendered application can test this setting before launching
its process. The setting affects every window and may limit throughput
at higher resolutions. No conclusion about hardware GPU performance
or a sustained default-player win follows from these measurements.

## External comparison

[Four additional pairs](reference.jsonl) used the same environment
setting for both players and the [E44 protocol](../e44-sound/).
The mpv 0.40.0 developers' [direct X11 video output](https://github.com/mpv-player/mpv/blob/v0.40.0/video/out/vo_x11.c)
remains the stronger CPU-only reference on this machine. See
[E13](../e13-reference/) for differences between players and
[E43](../e43-audio/#credits-and-licenses) for licenses.
The external player runs separately with software decode.
gpui-av still renders through GPUI.

| Player | Active CPU % | Active RSS MiB | Paused CPU % | Losses |
| --- | ---: | ---: | ---: | ---: |
| mpv x11 | 18.85 | 80.92 | 0.00 | 0 renderer, 0 decoder |
| gpui-av | 29.38 | 166.63 | 0.62 | 6 of 960 intervals |

The within-pair median gap was 9.89 CPU points and 86.04 MiB.
All four gpui-av runs used more of both. Its CPU ranged from
26.59 to 32.40%. All 80 gpui-av seeks were exact. Both players'
monitored offsets were stable. These counters do not measure
physical presentation or A/V sync at a speaker.

## Credit

Thanks to Mesa's LLVMpipe developers for exposing the
[worker setting](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-25.0.7/src/gallium/drivers/llvmpipe/lp_screen.c).
The Debian mesa-vulkan-drivers 25.0.7-2+deb13u1 copyright file lists
the general MIT terms and per-file exceptions. See the Linux kernel
contributors' [schedstat documentation](https://docs.kernel.org/scheduler/sched-stats.html)
for the exported counters. This experiment uses installed interfaces.
No external implementation or media bundled.
See [E55](../e55-drops/#attribution) for the GStreamer authors and
licenses and [E43](../e43-audio/#credits-and-licenses) for audio checks.
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

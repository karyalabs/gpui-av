# E31 — Where does the Linux playback gap start?

Does gpui-av already cost more than mpv before displaying the video?
How much CPU time is spent in a separate display server?

## Setup

Use the [E13 runner](../e13-reference/) on the same Debian 13 host,
Intel Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800 at
1×, software Vulkan via Mesa lavapipe, no sound device or GPU. Rust
1.100.1, stock GPUI 0.3.16, GStreamer 1.26.2, mpv 0.40.0. Player code
at `e339cf4`. All runs use the SHA-256 verified 640×360 H.264/AAC
*Big Buck Bunny* sample © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Each mode starts eight fresh processes, alternating which player
runs first in each pair. Measure ten seconds after three seconds
of warmup. Both players are muted. mpv uses null audio, GStreamer
uses automatic fallback. Real audio device costs remain open.

- [Visible](video.jsonl) uses 800×530 windows with controls. The
  stock GPUI image path has no overlay. mpv renders its own X11 window.
- [Windowless video](unmounted.jsonl) leaves audio and video running.
  mpv uses its null video output with software decode. Require decoded
  dimensions and the negotiated output. gpui-av uses the backend lab
  without a mounted view. Require unmounted frames and zero submissions.
  GStreamer still negotiates a video sink format. mpv can skip conversion
  with null output. These are costs of running each pipeline without
  a visible picture, not isolated codec timings.
- [Audio only](audio.jsonl) disables video on the same input.

## Visible results

CPU percentages use one core as 100%. Each cell is a median over
four processes unless specified. CPU and resident memory cover the
player alone. The eight-second sample uses separate process counters
at paired endpoints. At 100 Hz one tick is about 0.125 points.

| Visible playback | mpv x11 | gpui-av |
| --- | ---: | ---: |
| Ten-second CPU % | 21.70 | 38.96 |
| CPU range % | 20.10–39.40 | 31.13–48.41 |
| Active RSS MiB | 79.52 | 168.44 |
| Active proportional memory MiB | 77.27 | 157.91 |
| Paused CPU % | 0.00 | 0.42 |
| Reported drops total | 12 renderer, 0 decoder | 10 |
| Eight-second player CPU % | 22.50 | 39.50 |
| Eight-second Xvfb CPU % | 2.00 | 3.56 |
| Eight-second combined CPU % | 24.50 | 43.25 |

Sum each pair before taking the median. Xvfb does not explain the
difference. The GPUI process alone spent a median 21.18% of one core
on llvmpipe worker threads. Even the lowest full-player CPU exceeded
30%. Two runs per player reported drops, including 11 in one mpv
run. gpui-av submitted 234, 240, 233 and 240 pictures. Counts use
different pipeline boundaries and cannot establish scanout parity.

From window creation to first observed GPUI picture took 596 ms.
The median per-run p95 over 20 paused seeks was 62.87 ms and the
median worst clock offset was 71.45 ms. mpv took 336 ms from launch
to playback restart, 55.11 ms for one paused exact seek and reported
0.013 ms end-of-window A/V offset. These events differ. Neither
clock measure establishes physical sync. After 500 ms, proportional
memory was 153.63 MiB with the GPUI window still alive and 77.50 MiB
after mpv stopped. Neither process had exited. Idle counters can
round down to zero.

## Windowless results

| Median | mpv video | gpui-av video | mpv audio | gpui-av audio |
| --- | ---: | ---: | ---: | ---: |
| Active CPU % | 2.90 | 3.83 | 1.05 | 0.99 |
| RSS MiB | 55.37 | 65.07 | 46.05 | 52.94 |
| Active proportional memory MiB | 53.14 | 63.36 | 43.82 | 51.17 |
| File-backed proportional MiB | 22.80 | 32.83 | 24.09 | 31.82 |
| Anonymous proportional MiB | 30.32 | 30.62 | 19.72 | 19.36 |
| Proportional MiB after release | 53.42 | 65.80 | 43.85 | 51.92 |
| Paused CPU % | 0.00 | 0.16 | 0.00 | 0.15 |
| Startup ms | 188.79 | 170.49 | 199.26 | 158.19 |
| Paused seek ms | 24.18 | 23.33 | 12.17 | 1.70 |

mpv measures launch to playback restart and waits for restart on seek.
gpui-av measures entity open to Playing and waits for seek completion.
See the [lab](../../lab/examples/backend.rs). No windowless GPUI sync
measurement is available here. mpv reported a median 0.0085 ms final
clock offset in video mode. After release, the lab verifies the entity
is gone. Process memory includes retained libraries and allocator pages.

Each gpui-av video run counted 240 unmounted replacements, zero
submissions and zero drops. mpv reported one output drop and zero
decoder drops across the four runs. CPU ranged from 2.70 to 10.80%
for mpv and 3.48 to 4.16% for gpui-av. Keep the slow first mpv run.
All eight audio-only trials disabled video.

## Decision

The visible CPU gap is much larger than the windowless video gap.
Prioritize repeated image composition on the software renderer and
test shared textures on real GPUs. Do not infer a hardware result from
lavapipe. For windowless video, the 10.22 MiB proportional memory gap
includes a 10.03 MiB difference in file-backed pages. Identify the
mapped libraries and their first use before shrinking decode queues.
Individual medians need not sum to the median total. Keep stock GPUI
and the existing backend defaults. These samples do not demonstrate
a performance win over mpv.

## Reproduce

Use a dedicated X server with no other clients. Set DISPLAY and
XSERVER_PID to that display and its process ID. Use a writable cache.
See [E13](../e13-reference/) for dependencies and timing boundaries.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
cargo build --release --locked -p gpui-av-lab --example pacing --example backend
lab=target/release/examples
run=experiments/e13-reference/compare.py
python3 "$run" "$lab/pacing" --vo=x11 --hwdec=no --ao=null --lifecycle --memory --display-pid "$XSERVER_PID"
python3 "$run" "$lab/backend" --unmounted --ao=null --memory --threads
python3 "$run" "$lab/backend" --audio --ao=null --memory --threads
python3 -m unittest discover -s experiments/e13-reference
```

## Sources

Credit the [mpv developers](https://github.com/mpv-player/mpv/blob/v0.40.0/Copyright)
for the independent reference, [null output](https://github.com/mpv-player/mpv/blob/v0.40.0/video/out/vo_null.c)
and [IPC and properties](https://github.com/mpv-player/mpv/blob/v0.40.0/DOCS/man/ipc.rst).
The E13 runner controls a separately installed executable. No player
code or assets copied. See [E13](../e13-reference/) for license details.

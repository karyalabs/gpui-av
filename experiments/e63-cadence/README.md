# E63 · Did video stop when the foreground callback was late?

[The native probe](../e40-native/) sometimes receives a ten-second
timer callback several seconds late on a hosted Mac. Compare submitted
and dropped pictures with the actual source timestamps, independently
of the time taken to return to the foreground. Sample CPU when the background
task observes the timer and schedule a separate RSS read. Preserve the full foreground
interval and its original process counters. This adds no timer, frame
request, renderer change or steady-state player work.

## Earlier native trials

[Raw video rows](hosted.jsonl) from a326e98 on hosted
[arm64 macOS](https://github.com/karyalabs/gpui-av/actions/runs/49262934884/job/151561257274)
and [AMD64 Windows](https://github.com/karyalabs/gpui-av/actions/runs/49262934884/job/151561257823).
One 800×530 player with visible controls, muted native sound, stock GPUI
0.3.16. CPU is percent of one core over the **whole** recorded interval.
The two long runs remain excluded from ten-second performance comparisons.
The older version did not measure process counters at the background wake.

| Trial | Wall s | Wake to foreground ms | CPU % | RSS MiB | Submitted / intervals | Drops |
|---|---:|---:|---:|---:|---:|---:|
| Mac lifecycle | 17.800 | 7757.27 | 16.59 | 65.44 | 427 / 427 | 0 |
| Mac timing A | 10.022 | 0.53 | 14.92 | 66.36 | 241 / 241 | 0 |
| Mac timing B | 10.006 | 0.23 | 15.86 | 71.95 | 240 / 240 | 0 |
| Mac timing B | 10.004 | 0.09 | 16.07 | 71.22 | 240 / 240 | 0 |
| Mac timing A | 11.832 | 1799.02 | 16.19 | 71.47 | 284 / 284 | 0 |
| Windows lifecycle | 10.003 | 0.04 | 47.02 | 83.70 | 240 / 240 | 0 |

B requests GPUI's activity guard. The two slow Mac callbacks still
accounted for every packet interval with less than one frame of difference
between the picture span and media time. This is consistent with playback
continuing during delayed dispatch. Endpoints cannot establish uniform
delivery, physical presentation, or why the callback was delayed. Keep
the production activity policy unchanged.

Across 24 archived GPUI video and timing attempts from E40 and this
directory, two older Windows attempts lacked usable endpoints. All 22
others reconciled their totals. Yet two earlier Mac rows had picture
spans **30.46 frames shorter** and **32.39 frames longer** than the media
clock advance (macos-first and macos-audio). Check clock agreement as
well as frame totals. Do not pool timings across these historical builds.

## Linux measurement overhead

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb at
1280×800, Mesa lavapipe, GStreamer 1.26.2, muted controls, same verified
640×360 MP4, Rust 1.100.1 and stock GPUI. Each timing command below
uses four trials per design via its ABBA sequence. The guard is inert on Linux.

The initial experiment read CPU and then RSS synchronously on the
background timer task before allowing the foreground to resume. It used
the previous memory-stats reader, which builds and parses a string
containing all Linux process mappings. Wake to foreground took 32.531,
41.627, 13.799 and 20.193 ms. Discard that design. The final probe
queues the RSS read independently, joins after the foreground snapshot,
and uses the kernel's aggregate RSS when available. [Wake to foreground](linux.jsonl)
took 2.335, 3.757, 0.129 and 0.169 ms.

| Median or count | Inline prototype | Independent |
|---|---:|---:|
| CPU read and inline RSS or enqueue ms | 21.050 | 0.081 |
| Wake to foreground ms | 26.362 | 1.252 |
| Whole interval CPU % | 35.67 | 34.35 |
| RSS MiB | 168.61 | 167.67 |
| Submissions / drops | 950 / 13 | 957 / 3 |

The separate reads took 3.62–5.55 ms. These series ran sequentially
and changed both dispatch and RSS collection. They measure probe
overhead. The prototype was never a shipping player. Do not attribute
differences in playback CPU or drops to a playback optimization.

## Method and reproduction

[E35](../e35-accounting/) verifies the SHA-256 and extracts all 1,440
presentation timestamps with ffprobe. The pinned film has ticks 0 to
35,975 in steps of 25 at 600 Hz. Hosted probes can use the verified grid
without installing ffprobe. Both paths verify the actual file and record
digest. Convert each picture timestamp to the nearest tick within 1 µs.
Subtract packet indices to count elapsed intervals. The residual is that
count minus submissions and reported drops. Keep losses visible even
when the residual is zero. Flag clock discrepancies above two frames to
allow for sampling at opposite frame boundaries. This is a diagnostic
threshold specific to this constant-rate sample.

```bash
bash scripts/fetch-real-clips.sh --sample
e=experiments/e63-cadence
python3 -m unittest discover "$e"
python3 "$e/audit.py" --verify-grid experiments/e40-native/*.jsonl "$e/hosted.jsonl"
# The historical set includes invalid and incomplete attempts, so expect exit 3.
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
cargo build --locked --release -p gpui-av-lab --example pacing
python3 experiments/e40-native/probe.py --timing > timing.jsonl
python3 "$e/audit.py" timing.jsonl
```

The native workflow saves cadence.jsonl even when attempts fail.
`sample_ms` covers CPU sampling and queuing the RSS read. `dispatch_ms` measures the
remaining wait. CPU is tied to `wake_seconds`. The independent
RSS interval starts at `rss_start_seconds` and lasts `rss_read_ms`
milliseconds. It can finish after the foreground snapshot. Never
divide the foreground submission count by this shorter time. A late
background wake can also invalidate a ten-second sample.

## Credits

[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). The experiment
extends gpui-av's E35 and E40 probes. Zed Industries and GPUI contributors'
[Apple dispatcher](https://docs.rs/crate/gpui-pre-apple/0.3.16/source/src/dispatcher.rs)
and [executor](https://docs.rs/crate/gpui-pre/0.3.16/source/src/executor.rs)
provide the timer, foreground dispatch and activity guard (Apache-2.0).
No external implementation, codecs or video copied into this experiment.

The Linux memory reader extends gpui-av's existing
[rollup probe](../../lab/examples/support/memory.rs) using the Linux
kernel contributors' [procfs interface](https://docs.kernel.org/filesystems/proc.html)
(GPL-2.0-only kernel, read through procfs). It falls back to Arc-blroth
and contributors' [memory-stats 1.2.0](https://docs.rs/crate/memory-stats/1.2.0/source/src/linux.rs)
(MIT OR Apache-2.0) if the rollup is missing or malformed.

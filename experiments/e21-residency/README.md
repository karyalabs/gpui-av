# E21 — What does a second player cost in an existing GPUI host?

## Question

How much memory is resident before the first player opens? When an
app keeps an old view and player handle, can it release the old decoder
without destroying those entities? Compare pausing a resumable session
against explicitly closing one the user has dismissed.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, 1280×800 Xvfb,
Mesa lavapipe software Vulkan, Rust 1.100.1, stock GPUI 0.3.16 and
GStreamer 1.26.2. Default buffering, no overlay. Same SHA-256 verified
640×360 H.264/AAC excerpt of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Muted.
No GPU, physical sound output or HDR display.

One binary, four pairs per media mode alternating AB, BA, AB, BA.
Each process opens one 800×530 window with a text label. Wait one
second, register platform backends, then wait one more second for
background initialization. These are point samples, with warmed
system caches. The change from the app callback to an open window
includes graphics, fonts and window creation. The registration
interval includes background GStreamer loading. Neither difference
identifies a single library's cost.

For each of two consecutive sessions, create a fresh player and full
shared controls, wait for Playing and (for video) the first submitted
picture, warm up three seconds and sample ten seconds. Replace the
visible view with the label. Either pause or close the player. Wait
500 ms and measure again. Retain **both** the player and its controls
until both sessions have run. Then drop handles in reverse order,
allowing 500 ms after each release and checking the weak player handle
has expired. One session plays at a time. Both sessions use the same
local file. Audio-only mode still has a window and transport controls.

CPU percent is relative to one core. Memory in MiB uses
[E20's Linux page accounting](../e20-memory/). PSS divides shared
pages by the number of mappings. RSS counts them in full. Both cover
the entire process. State, descriptor counts, threads, clock movement,
frame counters and memory are recorded in the raw runs. The command
timer measures the synchronous GPUI update, excluding the 500 ms wait.
Opening time excludes window creation and platform registration.
The benchmark uses the original close implementation. The final code
also invalidates bare mounted video views when closing and guards
against assigning captions after close. The two policies share the
same playback code until the first session is dismissed.

## Results

### [Video with controls](video.jsonl)

Median total process memory at each stage. The first session is still
referenced throughout the second. Earlier stages show run-to-run
variation before the policy takes effect.

| Stage | Pause PSS | Close PSS | Pause RSS | Close RSS |
| --- | ---: | ---: | ---: | ---: |
| App callback | 11.75 | 11.62 | 12.57 | 12.44 |
| Window with text | 91.05 | 90.98 | 101.06 | 100.99 |
| Registered backend | 95.89 | 95.80 | 106.07 | 105.96 |
| First playing | 159.09 | 158.40 | 169.68 | 169.00 |
| First inactive | 159.21 | 153.09 | 169.80 | 163.69 |
| Second playing | 177.91 | 168.56 | 188.51 | 179.17 |
| Both inactive | 177.89 | 162.02 | 188.49 | 172.62 |
| Second handles dropped | 169.60 | 162.02 | 180.19 | 172.62 |
| All handles dropped | 160.58 | 162.02 | 171.17 | 172.62 |

The median within-process increase from first to second playback was
18.83 MiB PSS with pause and 9.40 MiB with close. Closing saved memory
while handles were retained in every pair. During second playback we
measured 51 vs 45 threads and 34 vs 30 file descriptors. After all
handles dropped, both groups had 45 threads and 26 descriptors. There
was no lasting memory advantage once the app dropped both players.
Allocators, loaded libraries and the host window can retain memory
after sessions end. A separate [100-cycle check](../e11-backend/notifications/)
covers repeated teardown.

| Second playback | Pause previous | Close previous |
| --- | ---: | ---: |
| CPU % | 39.61 | 40.33 |
| First picture ms | 118.17 | 95.98 |
| Submissions over 40 s | 942 | 944 |
| Reported drops over 40 s | 10 | 12 |
| Median of max clock offset ms | 61.03 | 65.38 |
| First session dismissal command ms | 0.83 | 7.43 |

The first baseline process reached 105.69% CPU before any dismissal
and accounted for seven drops during second playback. This noisy series
cannot establish a speedup or better frame delivery. Explicit teardown
costs time on the calling thread. Profile its tail on slower devices.

### [Audio transport in the same window](audio.jsonl)

| Second playback | Pause previous | Close previous |
| --- | ---: | ---: |
| PSS MiB | 139.26 | 138.43 |
| RSS MiB | 149.87 | 149.03 |
| Threads | 48 | 44 |
| File descriptors | 34 | 30 |
| CPU % | 5.01 | 5.07 |
| Time to Playing ms | 46.91 | 40.64 |
| First session dismissal command ms | 0.70 | 6.16 |
| PSS after both handles dropped MiB | 139.10 | 138.58 |

First-to-second PSS rose by a median 2.66 vs 1.82 MiB. Both audio
policies had zero presented and dropped video frames. For a backend
without a host window or controls use the [E20 reference](../e20-memory/).

**Decision.** Offer `VideoPlayer::close` when cached handles would
otherwise keep sessions alive. Expose this in the attachment controller
with `release_on_close()`. Keep pause as the resumable default. Avoid
holding old handles where possible. For the playing session, focus on
graphics and decoding costs separately. In the video pause series
opening the text window added a median 79.26 MiB PSS, registration
added 4.80 MiB and first playback added 63.31 MiB. The window cost is
already paid in a running GPUI application. Avoid extrapolating the
standalone footprint to every embedded player.

## Reproduce

Use Linux with readable smaps_rollup, Python 3, Git, Rust, a dedicated
display, system GStreamer plugins and a writable cache.

```sh
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
cargo build --locked --release -p gpui-av-lab --example residency
driver=experiments/e21-residency
out=$(mktemp -d)
python3 "$driver/compare.py" target/release/examples/residency >"$out/video.jsonl"
python3 "$driver/compare.py" target/release/examples/residency --audio >"$out/audio.jsonl"
python3 "$driver/summary.py" "$out/video.jsonl" "$out/audio.jsonl"
```

The probe uses gpui-av's existing session-drop contract and GPUI's
entity lifetimes. See [E12](../e12-transport/) for the shared control
design credits. No external implementation, media or plugin is bundled.

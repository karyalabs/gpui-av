# E13 — What does a mature player cost on the same machine?

## Scope

Use mpv as a reproducible external reference. It can expose its clock,
decoder, output, end-of-window sync offset and dropped frame counters
over its documented local IPC interface. A player can win on one GPU
and lose on another. The fastest valid result on each device is the
useful comparison. There is no universal winner.

Run both programs as fresh processes in AB, BA, AB, BA order with the
same SHA-256 checked 640×360 H.264/AAC film excerpt, *Big Buck Bunny*,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Use stock GPUI 0.3.16, no patch and no native overlay. Both windows are
800×530, with controls visible. mpv places its controls over the film
and GPUI reserves a strip under it. Audio runs open the same file with
video disabled, without creating a window. Muting keeps the audio clock
running. Each program warms up for three seconds and then plays for
ten seconds. Reject a run when media time differs by over half a second.

Measure the whole player process, excluding the test runner, display
server, drivers running in other processes and system audio services.
CPU 100% means one core. RSS is resident memory at the end of playback,
not peak memory or GPU allocations. Warm caches, driver versions,
display scaling, audio routing and the compositor can change results.
Do not subtract these values to estimate decoder cost.

mpv reports renderer drops and decoder drops separately. GPUI tracks
replacements and sink losses. Since [E35](../e35-accounting/), it
also counts selected upstream video drops on single-video streams. None measures scanout. The
mpv clock sample at the end is different from GPUI's worst measured
frame timestamp offset from the playback clock. Neither verifies
lip sync at a physical speaker. Startup to mpv playback-restart includes
process launch. GPUI measures from window creation to first observed
picture or from opening the audio entity to Playing. Do not rank these
different event boundaries.

## Reproduce

Install mpv separately and provide Python 3 with psutil. From the
repository root on Linux or macOS, with a real display and sound device,
run the following. The clip download uses the project's verified sample.

```sh
scripts/fetch-real-clips.sh --sample
cargo build --release --locked -p gpui-av-lab --example pacing --example backend
python3 experiments/e13-reference/compare.py target/release/examples/pacing --lifecycle
python3 experiments/e13-reference/compare.py target/release/examples/backend --audio
```

On Linux, add `--memory` to `--audio` or `--lifecycle` to record
private and proportional memory during playback and after stopping.
Requires access to smaps_rollup for the lab process and mpv child.
See [E20](../e20-memory/) for definitions, limits and reference data.

On Linux add `--modules` to enable thread accounting and record
proportional memory by executable and library just before sampling
threads. It requires procfs smaps access to both players. Only library
basenames and aggregate groups are recorded. Review these names
before publishing. See [E36](../e36-mappings/) for limitations.

On Linux add `--threads` for an eight-second CPU breakdown by thread
name. The optional collector reads task statistics at two endpoints
from outside the player. It starts four seconds after launching the
GPUI lab and one second into mpv's measurement. Check startup times
before treating this as steady playback. Each tick is about 0.125
percentage points at 100 Hz. The profile only includes threads present
at both endpoints with unchanged ID and start time. `new` and
`departed` count observed changes. Short-lived threads can disappear
between reads. Linux truncates names and unrelated work may share a
name. `[main]` is the process leader, and `[renamed]` groups threads
that changed names. Use process CPU for the ten-second comparison.
See [E24](../e24-simple/) for the instrumentation and results.

With a dedicated Linux X server, pass `--display-pid PID` for visible
playback. This enables thread sampling and reads whole-process CPU
ticks from /proc/PID/stat for the player and server over the same
eight seconds. The server PID, start time and name must remain stable
across trials. Use the PID of the server for DISPLAY. The runner cannot
separate other clients' work or detect an unrelated but stable PID.
The combined median uses per-run sums. Keep the ten-second player
metric separate. The legacy lab field `server_percent` uses its own
environment variables. See `thread_cpu.display_sample` for this pair.

For windowless video, use the backend example with `--unmounted`.
This selects mpv software decoding and null video output. The GPUI
backend must report frames replaced while unmounted and zero submitted
frames. See [E31](../e31-display/) for commands and interpretation.

Use the .exe paths on Windows. The runner uses Unix sockets on Linux
and macOS and a private named pipe on Windows. Confirm the measured
window dimensions, actual audio route, hardware decoder and presenter
before comparing systems. The harness rejects a fallback to a different
GPUI backend. Linux has been exercised here. The other adapters still
need runs on their target systems.

## Platform matrix

| Platform | Native playback to check | Independent reference | Evidence required |
| --- | --- | --- | --- |
| Linux | GStreamer, with and without hardware decode | mpv gpu-next on a real GPU, mpv x11 on a CPU-only X server | Record renderer, decoder, software or hardware output, audio route and display-server cost |
| macOS | AVPlayerLayer for video and AVPlayer for audio | mpv with VideoToolbox, optional IINA app check | Apple Silicon power, IOSurfaces, display headroom, output latency and frame loss |
| Windows | Media Foundation through MediaPlayerElement and MediaPlayer | mpv D3D11 with D3D11VA | Windows build, GPU, compositor cost, shared texture support and audio route |
| Web | Browser HTMLVideoElement and HTMLAudioElement with native controls | Same browser, same file with the GPUI web view | Sum renderer and GPU process deltas in an isolated profile and record getVideoPlaybackQuality, requestVideoFrameCallback and AudioContext latency |

The native checks in this matrix are pending unless explicitly listed
below. [E1](../e1-avfoundation/README.md) recorded 3,600 frames with
zero drops on an M4 Max using AVFoundation through GPUI, about 19%
CPU and 109 MB RSS. That run used a different 1080p60 file, a different
GPUI version and no paired reference. It is historical evidence only.

## Linux software reference

Debian 13, Intel Xeon Platinum 8573C, quota of four CPU cores and
16 GiB memory. Xvfb 1280×800 at 1×, Mesa lavapipe software Vulkan,
GStreamer 1.26.2 and mpv 0.40.0 with libplacebo 7.349.0. No GPU,
sound card or HDR panel. mpv uses null audio. GStreamer auto-selects
its fallback when no audio hardware opens. This measures software
playback under those conditions, not speaker output or power use.
A writable XDG cache was available to both players. Rust 1.100.1 with
CARGO_PROFILE_RELEASE_OPT_LEVEL=2 and CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64.

```sh
python3 experiments/e13-reference/compare.py target/release/examples/pacing --vo=x11 --hwdec=no --ao=null --lifecycle
python3 experiments/e13-reference/compare.py target/release/examples/pacing --software-vulkan --hwdec=no --ao=null
python3 experiments/e13-reference/compare.py target/release/examples/backend --audio --ao=null
```

The x11 output here is mpv's own standalone window, independent of the
GPUI application. All GPUI measurements use full controls on the stock
image path. The other mpv configuration forces gpu-next onto the CPU.
It measures the cost of emulating a GPU pipeline. Do not use that
configuration to claim a win over mpv on real hardware.

In lifecycle mode the GPUI run records the first observed picture
(polling at 5 ms), three seconds of subsequent warmup, ten seconds of
playback, then a 250 ms pause settlement and two seconds of idle CPU.
It issues 20 paused seeks, requiring both a completion event and another
submitted picture with the player clock within 250 ms of the target.
The first seek is to four seconds. The nearest-rank p95 is the 19th
sorted observation. Release replaces the root with an empty view and
checks after 500 ms that the player entity is gone. The window and
renderer remain alive. Audio uses the windowless E11 protocol. mpv
uses a single paused exact seek to four seconds, waiting for playback
restart plus clock position. Its process CPU clock is sampled through
psutil, so idle readings can round down to zero.

## Results

Medians of four processes per player. Drops are totals over the four
10 s measurement windows. mpv reported no additional decoder drops.

| Run | Player | CPU % | RSS MiB | Drops |
| --- | --- | ---: | ---: | ---: |
| [Direct software](mpv-x11.jsonl) | mpv x11 | 24.05 | 79.83 | 2 |
| Direct software | gpui-av | 61.95 | 170.99 | 27 |
| [Software Vulkan](mpv-vulkan.jsonl) | mpv gpu-next | 348.84 | 166.77 | 38 |
| Software Vulkan | gpui-av | 35.91 | 171.00 | 7 |

mpv's direct CPU renderer is the stronger software baseline. In its
paired series gpui-av used 2.58 times the CPU and 2.14 times the
resident memory, and lost more pictures. The GPUI runs ranged from
39.76% to 78.61% CPU in that series. Even the lowest GPUI reading
across both series (33.84%) was above the highest mpv x11 reading
(25.30%). A precise portable speed ratio cannot be inferred from this
host. The renderer workloads differ, and the X server is excluded.

The direct software series used the new GPUI lifecycle probe. Median
time to first submitted picture was 568 ms. Median per-run worst drift
was 65.9 ms. Median first paused seek was 60.7 ms and median per-run
p95 was 97.6 ms. Paused CPU was 0.66%. After removing the player from
the window, resident memory was 165.98 MiB. The renderer and libraries
make up part of that cost. mpv restarted after its single seek in
42.5 ms and its paused CPU was below the process clock's resolution.
The earlier Vulkan series used the normal pacing probe without the
extra lifecycle measurements.

[Audio only](mpv-audio.jsonl) used 1.50% CPU and 46.04 MiB for mpv
versus 1.51% and 54.31 MiB for gpui-av. Treat the CPU difference as
a tie. gpui-av used 8.27 MiB more memory. Paused CPU was below the
measurement resolution for mpv and 0.16% for gpui-av. The paused seek
events took 12.2 ms and 3.4 ms respectively. These are API events,
not audible output. gpui-av held 54.55 MiB after releasing the player.

## Attribution and verification

The independent Python runner uses [mpv's JSON IPC and properties](https://github.com/mpv-player/mpv/blob/v0.40.0/DOCS/man/input.rst)
and [built-in controller](https://github.com/mpv-player/mpv/blob/v0.40.0/player/lua/osc.lua)
by the mpv, MPlayer and mplayer2 contributors. See the
[mpv license inventory](https://github.com/mpv-player/mpv/blob/v0.40.0/Copyright).
The Debian 13 binary used here (0.40.0-3+deb13u1) is GPL-3.0-or-later
according to its packaged copyright file. mpv runs out of process and
is neither linked nor distributed. Jay Loden, Dave Daeschler, Giampaolo Rodolà and contributors'
[psutil](https://github.com/giampaolo/psutil/blob/master/LICENSE)
(BSD-3-Clause) reads CPU and RSS. No third-party sources copied.
The earlier [E9 review](../e9-renderer/README.md) credits the Plays,
gpui-media, Alhazen and Jellybeam developers and records the licenses
for the presentation strategies under consideration.

Run `python3 -m unittest discover -s experiments/e13-reference` to
exercise interleaved IPC events, unavailable properties and presenter
checks. Mocked presenter checks are not platform playback tests.

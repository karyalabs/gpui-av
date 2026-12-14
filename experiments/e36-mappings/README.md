# E36 — How much memory belongs to the host executable?

[E31](../e31-display/) measured a 10.22 MiB windowless PSS gap with
mpv. Most of the difference was file-backed. Does it come from the
player binary, multimedia libraries or other mappings? Does the built-in
GPUI headless mode help a dedicated audio process?

## Setup

Debian 13, Intel Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb
1280×800 at 1×, Mesa lavapipe software Vulkan, Rust 1.100.1, stock GPUI
0.3.16, GStreamer 1.26.2, mpv 0.40.0, psutil 7.2.2. No physical GPU
or audio device. Code from 99fc252 with the external probe below.
Identical SHA-256 checked 640×360 H.264/AAC MP4 sample of *Big Buck
Bunny*, © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Muted, mpv null audio, GStreamer system fallback. No hardware,
speaker sync, power or HDR conclusions.

Follow [E13](../e13-reference/). Four pairs per mode in ABBA ABBA
order, fresh processes, three seconds warmup, ten seconds active, two
seconds paused, seek and release. CPU is the process total as a percent
of one core. RSS at the end of active sampling. PSS divides shared pages
among the processes mapping them. Sample PSS again 500 ms after stop.
The first windowless mpv process overlapped local build and test work.
Retain it. Treat CPU on this shared machine as descriptive only.

The [new sampler](../e13-reference/modules.py) reads each child's
Linux smaps once via psutil before the eight-second thread sample,
about four seconds after starting GPUI or four seconds after mpv's
playback restart. This adds observer overhead. The mapping totals
count PSS in KiB including private pages in file mappings. They differ
from file-backed PSS alone. Per-mapping integer rounding and the earlier
sample time can also make them differ from end-of-window smaps_rollup.
Executable includes all statically linked dependencies. Library groups
use basenames, so different files with the same basename are combined.
FFmpeg groups its core libav, libsw and libpostproc libraries. GStreamer
groups libgst libraries. Anonymous and special includes heap, stack and
unnamed mappings. Other paths includes data files and named shared
memory. [Grouping and medians](summary.py) use per-process sums before
taking each median. Columns need not add up. No addresses or full
mapping paths are recorded.

## Windowless video and audio

[Windowless video](unmounted.jsonl) decodes without a view. mpv uses
null video output. [Audio](audio.jsonl) disables video entirely. Both
GPUI tests use the standard application event loop with no open windows.
Startup timings have different boundaries. GPUI measures entity open
to Playing, mpv launch to playback restart. Paused seek completion
uses the backend event vs mpv restart. Times in ms, memory in MiB.

| Median | mpv video | GPUI video | mpv audio | GPUI audio |
| --- | ---: | ---: | ---: | ---: |
| Process CPU % | 4.95 | 8.06 | 1.35 | 1.36 |
| RSS | 55.32 | 65.65 | 46.25 | 53.46 |
| Executable PSS | 2.42 | 10.32 | 2.41 | 10.14 |
| GStreamer | 0 | 4.89 | 0 | 4.46 |
| FFmpeg | 6.13 | 5.08 | 5.66 | 4.63 |
| Other libraries | 23.64 | 22.78 | 24.28 | 22.76 |
| Anonymous or special | 19.82 | 20.35 | 10.48 | 9.29 |
| Other paths | 0.03 | 0.09 | 1.12 | 0.09 |
| Total mapping PSS | 52.03 | 63.51 | 43.95 | 51.37 |
| End PSS | 53.03 | 63.94 | 44.02 | 51.63 |
| PSS after release | 53.31 | 66.40 | 44.07 | 52.55 |
| Startup | 184.20 | 191.32 | 218.79 | 147.13 |
| Paused CPU % | 0.00 | 0.23 | 0.00 | 0.17 |
| Seek | 36.43 | 37.13 | 13.16 | 1.86 |

Neither video process reported drops. GPUI recorded 960 unmounted
replacements and zero submissions. mpv's median final clock offset
was 0.009 ms. No comparable GPUI sync measurement without a view.
All audio trials disabled video. Zero CPU can reflect counter resolution.

The difference between executable medians was 7.90 MiB for video and
7.73 MiB for audio. That includes GPUI and the Rust host. A GPUI app
that already runs cannot count the entire mapping again per player.
Do not target a ten-MiB saving by shrinking frame buffers based on this
comparison. Anonymous and special mappings differed by only +0.53 MiB
for video and −1.19 MiB for audio. These groups cannot isolate all
decoder allocations.

## Visible results

[Full player](lifecycle.jsonl), 800×530 with controls always visible
and an 800×450 picture. mpv draws its controls over the movie with
software decode and x11 output. GPUI draws a separate control strip
using its stock renderer, without an overlay. The software renderer
runs inside the GPUI process. X server CPU is outside these figures.
See [E31](../e31-display/) for separate display-server measurements.

| Median | mpv | GPUI |
| --- | ---: | ---: |
| Process CPU % | 20.80 | 38.41 |
| RSS MiB | 79.76 | 168.96 |
| Executable PSS MiB | 2.54 | 18.74 |
| GStreamer | 0 | 4.89 |
| FFmpeg | 6.29 | 5.08 |
| LLVM + lavapipe | 0 | 25.38 |
| Other libraries | 25.51 | 28.91 |
| Anonymous or special | 36.61 | 57.99 |
| Other paths | 1.12 | 16.82 |
| Total mapping PSS MiB | 72.07 | 157.82 |
| End PSS MiB | 77.48 | 158.28 |
| PSS after release MiB | 77.73 | 154.05 |
| Startup ms | 327.62 | 628.83 |
| Paused CPU % | 0.00 | 0.47 |
| First seek ms | 39.84 | 46.36 |

GPUI submitted 957 out of 960, with three reported drops in the last
run. Each ten-second window balanced exactly against the [E35](../e35-accounting/)
packet timestamps. All 80 paused seeks reached the requested picture
with median per-process p95 of 70.59 ms. mpv reported five output
drops and zero decoder drops. GPUI's median maximum picture offset
was 39.66 ms. mpv's median final clock offset was 0.01 ms. These use
different sampling points, as do launch to playback restart for mpv
and window creation to first submitted picture for GPUI.

The visible gap is much larger than the windowless gap. LLVM and
lavapipe alone account for 25.38 MiB of mapped PSS. The other paths
category includes shared memory, so it cannot all be assigned to
textures. A physical GPU and a running host app may share very
different costs. Keep those trials separate. mpv leads on CPU and
RSS here. The 30% target and perfect frame delivery remain open.

## Dedicated audio process

[Eight runs](headless.jsonl) of the same backend executable, audio
only, ABBA twice. For B, the launcher sets ZED_HEADLESS only on its
child. The pinned Linux platform uses the same headless constructor
path for this setting and the public headless API. A keeps the normal
X11 connection without opening a window. This isolates launch mode
within the harness. It does not measure a smaller application binary.

| Median | Normal | Headless |
| --- | ---: | ---: |
| Initial RSS MiB | 12.49 | 10.58 |
| Active RSS MiB | 53.54 | 52.15 |
| Active PSS MiB | 51.77 | 50.27 |
| RSS after release MiB | 53.83 | 52.38 |
| CPU % | 1.18 | 1.37 |
| Time to Playing ms | 145.18 | 156.82 |
| Paused CPU % | 0.15 | 0.21 |
| Seek ms | 2.11 | 2.96 |

All four pairs used less RSS with headless launch. Normal CPU samples
were 1.22, 1.15, 1.03 and 1.79%. Headless samples were 1.03, 5.21,
1.52 and 1.22%. No CPU improvement established. Both modes disabled
video in all eight runs and completed the pause and seek checks.

Use the public API for a dedicated process as in
[listen](../../crates/gpui-av-platform/examples/listen.rs). It uses
the platform crate with no player view, calls audio_only and waits for
events until completion or failure. The [smoke test](check_listen.py)
clears display variables and the headless override. On this host the
one-second silent PCM WAVE completed in 1.617 s including startup.
A nonexistent file returned 1 and missing arguments returned 2.
Check audible output on a real device. Keep normal application launch
for hosts that need a display. Do not set global environment variables
in the library.

## Reproduce

Use a dedicated Linux X display with a writable cache and the system
dependencies from E13. Start with ZED_HEADLESS unset.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
cargo build --release --locked -p gpui-av-lab --example pacing --example backend
d=experiments/e36-mappings
lab=target/release/examples
run=experiments/e13-reference/compare.py
out=$(mktemp -d)
python3 "$run" "$lab/backend" --unmounted --ao=null --memory --modules > "$out/unmounted.jsonl"
python3 "$run" "$lab/backend" --audio --ao=null --memory --modules > "$out/audio.jsonl"
python3 "$run" "$lab/pacing" --lifecycle --ao=null --vo=x11 --hwdec=no --memory --modules > "$out/lifecycle.jsonl"
python3 "$d/headless.py" "$lab/backend" > "$out/headless.jsonl"
python3 "$d/summary.py" "$out/"*.jsonl
PYTHONPATH=experiments/e35-accounting python3 - "$out/lifecycle.jsonl" <<'PYTHON'
import compare, json, sys
index = compare.timestamps()
with open(sys.argv[1]) as lines:
    for row in map(json.loads, lines):
        if row.get("player") == "gpui":
            print(compare.audit(row, index))
PYTHON
cargo build --release --locked -p gpui-av-platform --example listen
python3 "$d/check_listen.py" "$lab/listen"
python3 -m unittest discover -s experiments/e13-reference
```

## Credit

- Zed Industries, Inc. and GPUI contributors for
  [headless application construction](https://docs.rs/crate/gpui-pre-platform/0.3.16/source/src/gpui_platform.rs)
  and [Linux mode selection](https://docs.rs/crate/gpui-pre-linux/0.3.16/source/src/linux.rs).
  Verified both published manifests declare Apache-2.0 and both licenses
  match the [retained license](../../patches/LICENSE-APACHE).
- Jay Loden, Dave Daeschler, Giampaolo Rodolà and contributors,
  [psutil Linux memory_maps](https://github.com/giampaolo/psutil/blob/release-7.2.2/psutil/_pslinux.py),
  © 2009, BSD-3-Clause verified in the installed distribution.
- mpv, MPlayer and mplayer2 contributors for the separate reference
  process and [IPC](https://github.com/mpv-player/mpv/blob/v0.40.0/DOCS/man/ipc.rst).
  [E13](../e13-reference/) records the Debian binary's GPL-3.0-or-later
  licensing and links its license inventory. No code or assets copied.

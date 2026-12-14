# E20 — Where is the resident memory?

## Questions

How much of the process footprint is private, anonymous or backed by
files during playback and after stopping? Can reducing the decoded
queue save memory on stock GPUI without sacrificing delivery? What
does the same OS report for mpv playing the same source?

## Setup

Base 7f49558 with the same memory instrumentation on both sides of the
queue comparison. Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB,
dedicated Xvfb at 1280×800, Mesa lavapipe software Vulkan, stock GPUI
0.3.16, GStreamer 1.26.2, Rust 1.100.1. No physical GPU, audio device
or HDR panel. Same SHA-256 verified 640×360 H.264/AAC excerpt of
*Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Muted playback,
automatic GStreamer fallback and mpv null audio. Full player uses the
800×530 window with controls and stock image presentation. No GPUI
patch, overlay, decoder ranking change or host allocator tuning.

Fresh processes, four pairs in AB, BA, AB, BA order. Three seconds
warmup, ten seconds active, pause and measure two seconds idle, then
seek and release. [E11](../e11-backend/) describes the windowless
backend protocol. [E13](../e13-reference/) defines the full lifecycle
and mpv comparison. All medians except total submissions and drops
over 40 s. CPU percent is relative to one core and excludes Xvfb.

### Interpreting the memory numbers

The lab reads [Linux smaps_rollup](https://docs.kernel.org/filesystems/proc.html)
outside the CPU sampling interval when GPUI_AV_MEMORY is set. Only
aggregate counters in KiB are recorded. No paths, addresses or device
identifiers. The companion driver reads the same counters from its
own mpv child. Missing optional breakdown fields are unknown.

- **RSS** counts resident pages in full, even shared ones. The original
  fast RSS measurement is retained for continuity. A subsequent page
  table walk can differ due to counter batching and timing.
- **Private** sums Private_Clean and Private_Dirty. Private pages can
  include file-backed code mapped only by this process.
- **PSS** divides shared pages among processes mapping them. The
  anonymous, file and shared-memory PSS fields break down PSS by
  backing. Private memory overlaps those fields. Do not add it again.
- **Released** is sampled 500 ms after release of the GPUI player or
  after mpv stop reaches idle. The GPUI video window stays open with
  an empty root. mpv can close output resources. Video GPUI performs
  20 paused seeks, while the other probes perform one. No claim of
  identical teardown work. RSS can grow on seek or remain high due to
  library pages, allocator caches and the renderer. One snapshot does
  not prove a leak or attribute pages to individual allocations.

## Queue experiment

The [diagnostic patch](queue.patch) requests max-size-buffers=1 on
GStreamer's internal video queue for known small AVC, leaving other
limits, decoder selection, audio and text queues alone. The queue
blocks upstream when full. No leaky mode or deliberate dropping.
The existing appsink already limits its own queue to one. This test
targets the separate queue upstream of the sink. Verbose queue timing
in a separate run showed about 125 ms of video queued at 24 fps and
about 42 ms with the change. The internal name `vqueue` is specific
to this playbin implementation. A different graph may ignore the
experiment. The name is unsuitable as a stable integration contract.

### Diagnostic results

| Metric | [Backend alone](backend.jsonl) stock → short | [Full player](full.jsonl) stock → short |
| --- | ---: | ---: |
| CPU % | 5.20 → 4.78 | 42.98 → 37.40 |
| Fast RSS MiB | 66.04 → 64.84 | 170.91 → 168.09 |
| Private MiB | 63.42 → 61.93 | 150.83 → 148.00 |
| PSS MiB | 64.48 → 63.00 | 160.42 → 157.59 |
| Anonymous PSS MiB | 30.66 → 29.06 | 76.68 → 73.85 |
| File PSS MiB | 33.80 → 33.94 | 67.26 → 67.24 |
| Shared memory PSS MiB | 0 → 0 | 16.51 → 16.51 |
| Released PSS MiB | 66.87 → 65.47 | 155.44 → 153.53 |
| Paused CPU % | 0.32 → 0.40 | 3.01 → 0.61 |
| Playing or first picture ms | 177 → 192 | 732 → 617 |
| First seek ms | 46.02 → 45.37 | 63.29 → 62.99 |
| Median p95 seek to picture ms | — | 70.17 → 71.64 |
| Median maximum drift ms | — | 94.56 → 40.57 |
| Submitted fps | — | 23.64 → 24.00 |
| Total submissions / reported drops | 0 / 0 → 0 / 0 | 913 / 22 → 960 / 1 |

Neither backend run submitted or copied pictures. The clock advanced
while unmounted. One full baseline process reached 93.94% CPU and
accounted for 16 drops. The timing window counts submissions and sink
drops independently. Their sum can differ from the nominal frame count.
Treat CPU and frame differences cautiously. All four pairs in both
series showed lower RSS with a smaller queue. The change in anonymous
memory includes any downstream effects on decoder pools and allocation
patterns. Two 640×360 I420 buffers alone hold about 0.66 MiB.

### Selecting by negotiated format

A second implementation listens for caps changes on a queue's sink
pad. It only registers for small, known local AVC movies. Check the
actual decoded media type, I420 format, positive dimensions up to
720×576 pixels in area, known positive frame rate up to 30 fps and
system memory. A queue must have a three-buffer limit and zero minimum
thresholds. Restore three on incompatible renegotiation if we set one
and the limit is still one. No hardcoded queue name. This does not
select a decoder or require a GPUI change. In a separate stats run
the system chose avdec_h264 and reported I420 system memory, a queue
change from three to one, then BGRA system memory at appsink.

[Windowless backend](backend-caps.jsonl) CPU went from 6.05 to 4.26%
and fast RSS from 66.15 to 64.55 MiB. Active PSS fell from 64.42 to
62.87 MiB and released PSS from 66.95 to 65.38 MiB. Paused CPU was
0.22 vs 0.16%, Playing took 195 vs 173 ms, and the paused seek took
41.73 vs 32.20 ms. Both had zero picture copies, presentations and
reported drops. Memory fell in every pair. CPU won two pairs and
lost two. The baseline hit 9.29% and 7.73% in two runs, so the
median change is weak evidence of a CPU improvement.

### Full player with format selection

Pooled medians use all eight processes per side, except total
submissions and drops over 80 s. The two series used the same
binaries. These builds compiled the new logic directly before gating
it behind the experimental feature. A separate release smoke test
with the Cargo feature verified the queue change.

| Metric | [First](full-caps.jsonl) | [Repeat](repeat-caps.jsonl) | Pooled |
| --- | ---: | ---: | ---: |
| CPU % | 42.79 → 40.66 | 40.90 → 41.19 | 41.28 → 40.83 |
| Fast RSS MiB | 170.69 → 169.18 | 170.70 → 169.04 | 170.69 → 169.18 |
| Submitted fps | 23.80 → 23.85 | 23.80 → 23.85 | 23.80 → 23.85 |
| Total submissions | 952 → 952 | 951 → 953 | 1903 → 1905 |
| Total reported drops | 8 → 6 | 8 → 7 | 16 → 13 |
| First picture ms | 687 → 501 | 561 → 530 | 637 → 520 |
| Median of maximum drift ms | 50.51 → 65.79 | 64.90 → 69.27 | 58.04 → 67.39 |
| Paused CPU % | 0.56 → 0.53 | 0.51 → 0.67 | 0.53 → 0.53 |
| Median of p95 seek to picture ms | 71.46 → 66.24 | 68.63 → 77.04 | 68.63 → 71.22 |
| Released fast RSS MiB | 165.99 → 164.69 | 166.08 → 164.35 | 166.02 → 164.56 |

**Decision.** Offer `gpui-av-gstreamer/short-queue` as an opt-in memory
tradeoff. Keep the normal queue by default. All eight pairs used less
memory with the change. The first series saw active PSS fall from
160.21 to 158.63 MiB, the repeat from 160.23 to 158.58 MiB. The CPU
benefit did not repeat consistently. Both series showed a higher
median maximum offset between media time and frame time at submission.
Less buffering may leave less room for scheduling delays. These runs
do not establish the cause or show how audible playback behaves on
physical hardware. Check those conditions before expanding the policy.

## Independent reference

The control here is the original queue policy, with memory sampling.
mpv 0.40.0 uses its own X11 software output with controls over the video,
while GPUI renders through software Vulkan with a separate control strip.
The active clocks, seeks, drops and session release boundaries differ
as described in [E13](../e13-reference/). Both play the same source
muted. The Linux comparison cannot rank other platforms.

[Audio only](audio.jsonl) used 2.40% CPU and 46.20 MiB fast RSS in
mpv vs 1.45% and 54.18 MiB in gpui-av. Paused CPU was 0.00% (limited
timer precision) vs 0.19%. Active PSS was 43.97 vs 52.38 MiB, including
19.86 vs 19.34 MiB anonymous and 24.10 vs 33.03 MiB file-backed.
Released PSS was 44.02 vs 53.12 MiB. The audio gap warrants profiling
loaded code and plugins before reducing buffer sizes. Neither process
had a video presentation path active.

[Full video](video.jsonl) compared mpv's standalone X11 output and
the stock player. Reported drops are totals across 40 s and use
different definitions. mpv reported zero decoder and zero output
drops. GPUI submitted 953 pictures and reported five drops. The
end-of-window offset in mpv and worst submission offset in GPUI are
different measures. Physical sync is unverified.

| Full video metric | mpv | gpui-av |
| --- | ---: | ---: |
| CPU % | 21.95 | 40.58 |
| Paused CPU % | 0.00 | 0.53 |
| Fast RSS MiB | 79.78 | 170.80 |
| Private MiB | 76.23 | 150.73 |
| PSS MiB | 77.51 | 160.31 |
| Anonymous PSS MiB | 51.45 | 76.49 |
| File PSS MiB | 26.09 | 67.28 |
| Shared memory PSS MiB | 0.00 | 16.51 |
| Released PSS MiB | 77.77 | 155.71 |

Roughly 41 MiB of the 83 MiB proportional gap is file-backed.
Addressing only live frame allocations would leave most of the gap.
Future work should separate graphics initialization and plugin loads
from per-player allocations, including a second player in one host.

## Reproduce

Use Bash on Linux with readable smaps_rollup, GStreamer, Python 3, psutil,
mpv 0.40.0 and a dedicated Xvfb display. Set SERVER_PID to its PID.
Run in the repository root after checkout of the experiment. Supply
a writable cache and the same release profile for both builds.

```sh
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
root=$(mktemp -d)
exp=experiments/e20-memory
for tree in stock short caps; do
  mkdir "$root/$tree"
  git archive HEAD | tar -x -C "$root/$tree"
  args=()
  if [ "$tree" = caps ]; then
    args=(-p gpui-av-gstreamer --features gpui-av-gstreamer/short-queue)
  fi
  if [ "$tree" = short ]; then
    git -C "$root/$tree" apply --no-index "$PWD/$exp/queue.patch"
  fi
  cargo build --release --locked --offline --manifest-path "$root/$tree/Cargo.toml" \
    --target-dir "$root/$tree/target" -p gpui-av-lab "${args[@]}" --example backend --example pacing
done
a="$root/stock/target/release/examples"
b="$root/short/target/release/examples"
GPUI_AV_MEMORY=1 python3 experiments/e11-backend/compare.py \
  "$a/backend" "$b/backend" >"$root/backend.jsonl"
GPUI_AV_MEMORY=1 python3 experiments/e2-gstreamer/frame-pacing/compare.py \
  "$a/pacing" "$b/pacing" --lifecycle --x-server-pid "$SERVER_PID" >"$root/full.jsonl"
c="$root/caps/target/release/examples"
GPUI_AV_GSTREAMER_STATS=1 "$c/backend" "clips/real/Big Buck Bunny.mp4"
GPUI_AV_MEMORY=1 python3 experiments/e11-backend/compare.py \
  "$a/backend" "$c/backend" >"$root/backend-caps.jsonl"
for run in full-caps repeat-caps; do
  GPUI_AV_MEMORY=1 python3 experiments/e2-gstreamer/frame-pacing/compare.py \
    "$a/pacing" "$c/pacing" --lifecycle --x-server-pid "$SERVER_PID" >"$root/$run.jsonl"
done
ref=experiments/e13-reference/compare.py
python3 "$ref" "$a/backend" --audio --ao=null --memory >"$root/audio.jsonl"
python3 "$ref" "$a/pacing" --lifecycle --vo=x11 --hwdec=no --ao=null --memory >"$root/video.jsonl"
python3 "$exp/summary.py" "$root"/*.jsonl
cargo test --locked -p gpui-av-lab --example backend --example pacing
cargo test --locked -p gpui-av-gstreamer --features short-queue only_known_sd -- --ignored
python3 -m unittest discover -s experiments/e13-reference
python3 -m unittest discover -s "$exp"
```

## Attribution

Credit to Wim Taymans and GStreamer contributors for
[playbin](https://gstreamer.freedesktop.org/documentation/playback/playbin.html)
and the [playsink implementation](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaysink.c),
and Erik Walthinsen and contributors for the
[queue](https://gstreamer.freedesktop.org/documentation/coreelements/queue.html).
The installed 1.26.2 playback and coreelements plugin metadata report
LGPL. The experiment uses their public properties and observes the
current graph. See [E13](../e13-reference/) for mpv IPC sources,
license and attribution. No external implementation or media bundled.

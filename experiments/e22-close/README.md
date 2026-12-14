# E22 — How long does closing a player block GPUI?

## Question

[E21](../e21-residency/) found that explicitly releasing a player freed
the old session while its handles were still live. Closing a playing
video took about 7 ms on the UI thread. Can we keep that thread responsive
while GStreamer joins its streaming threads?

## Design

Compare synchronous shutdown with the experimental Linux Cargo feature
`gpui-av-gstreamer/deferred-stop`. The default stays synchronous.

* Check that a file pipeline without source setup is stably playing.
  Avoid starting playback while disposing of an unopened or failed source.
* Request PAUSED on the calling thread. A first prototype required
  immediate success and frequently fell back to synchronous teardown.
  The measured version waits up to 2 ms for confirmation after requesting
  pause. The timeout only applies to that state query. State changes
  themselves, locks, scheduler delays and fallback can take longer.
* After a confirmed pause, GStreamer retains playbin and performs the
  NULL transition on its own worker. At most one transition may be
  pending. For contention, uncertain state, paused sessions, network
  URLs or authenticated playback, stop synchronously. GPUI objects and
  bus polling stay on their original thread.
* Both explicit close and last-handle disposal can use this path.
  The file and devices may still be held when close returns. Keep it
  disabled for hosts that must immediately reclaim an exclusive device
  or unload a library. Test rapid handoff, real speakers and process
  exit with physical devices before considering a default change.

Credit to the GStreamer developers for the asynchronous element state
change mechanism. Verified the [worker and reference lifetime](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstelement.c#L3836-L3885)
and [license notice](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstelement.c#L1-L21)
in 1.26.2, Copyright (C) 1999,2000 Erik Walthinsen and 2004 Wim Taymans,
GNU Library General Public License version 2 or later. This experiment
uses the system API. No upstream code or plugins are bundled.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1×, Mesa lavapipe Vulkan, GStreamer 1.26.2, stock GPUI 0.3.16,
Rust 1.100.1. No overlay, GPU, audio device or HDR screen. Same verified
640×360 H.264/AAC excerpt of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), muted.
Audio-only uses the same file with video disabled. AB then BA per mode
and probe, fresh process per run. The benchmark used the candidate before
moving the same logic into a Linux feature module.

### [Backend](reopen.jsonl)

Each process opens 50 players consecutively without mounting a view.
Poll every 20 ms until Playing at a position of at least 100 ms. Time
the synchronous close update, release the handle, wait 100 ms and check
that the weak handle has expired. CPU time covers the entire cycle including
opening, playback and the wait. RSS is sampled after each wait. No
visible pictures or display drop measurements in this probe.

| Mode | Close median / p95 / max ms | Open to 100 ms | CPU ms/cycle | RSS median / max MiB |
| --- | ---: | ---: | ---: | ---: |
| Video stock | 3.65 / 11.49 / 61.69 | 151 | 69 | 71.01 / 73.56 |
| Video deferred | 0.30 / 0.75 / 3.27 | 162.5 | 65 | 66.37 / 76.00 |
| Audio stock | 2.39 / 6.47 / 15.45 | 143 | 31 | 62.74 / 64.21 |
| Audio deferred | 0.27 / 0.99 / 47.49 | 142 | 31 | 60.46 / 61.33 |

Medians and nearest-rank p95 over 100 cycles per row including first
opens. All 400 checks found 24 descriptors. Video had 20 threads and
audio 18–19 under both policies. A deferred audio run had a 47.49 ms
outlier. These measurements include fallback and scheduling, with no
per-close record of which occurred. Video startup was slower by less
than a polling interval. The highest sampled video RSS increased and
the two stock processes ended at 72.48 and 67.30 MiB versus 70.55 and
66.89 MiB. More independent processes are needed to establish a memory
win. This test allows cleanup between opens.

### [Full player](residency.jsonl)

Use [E21's host](../e21-residency/) with explicit close for both builds.
Two sessions per process with shared controls in an 800×530 window.
Warm up for three seconds, sample ten seconds, remove the view, close,
wait 500 ms and keep the old entities alive. Four sessions per row.
CPU is percent of one core during playback. RSS covers the process.
Times, CPU and memory are medians. Frames are summed submissions and
drops across all four measured intervals. The clock column reports
the largest observed video timestamp offset. No physical scanout or
speaker timing was measured.

| Mode | Close ms | Ready ms | CPU | RSS MiB | RSS after close MiB | Submitted / dropped | Clock ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Video stock | 5.41 | 206.53 | 36.62% | 175.74 | 169.60 | 951 / 5 | 151.99 |
| Video deferred | 1.45 | 144.18 | 37.06% | 173.22 | 164.44 | 957 / 3 | 39.07 |
| Audio stock | 3.61 | 112.66 | 4.89% | 149.39 | 149.40 | 0 / 0 | — |
| Audio deferred | 0.68 | 144.18 | 4.78% | 149.25 | 149.28 | 0 / 0 | — |

Ready means Playing and, for video, the first submitted picture. Looking
only at the second session, video readiness moved from 155.86 to 90.43 ms
and audio from 45.55 to 77.82 ms. Each has only two observations per
variant. All inactive samples had 26 descriptors, with 45 video threads
or 43–44 audio threads for the process.

## Decision

Offer the faster return as an opt-in for hosts that can tolerate delayed
resource release. Keep the default synchronous. There is no playback
CPU win for video, no proof of lower steady-state memory use and no
guarantee on the worst close time. First-session playback precedes any
teardown, so differences there also show normal variation. Neither
configuration met 30% CPU or zero dropped frames. These short runs
cannot establish frame or sync improvements.

## Reproduce

From the repository root on Linux with the system dependencies in place.
Use a fresh output directory to avoid replacing earlier measurements.

```sh
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export CARGO_TARGET_DIR="$PWD/target"
out=$(mktemp -d)
mkdir "$out/stock" "$out/candidate"
cargo build --locked --release -p gpui-av-lab --example reopen --example residency
cp target/release/examples/{reopen,residency} "$out/stock/"
cargo build --locked --release -p gpui-av-lab -p gpui-av-gstreamer \
  --features gpui-av-gstreamer/deferred-stop --example reopen --example residency
cp target/release/examples/{reopen,residency} "$out/candidate/"
cp experiments/e22-close/summary.py "$out/"
for probe in reopen residency; do
  python3 experiments/e22-close/compare.py "$out/stock" "$out/candidate" "$probe" > "$out/$probe.jsonl"
done
python3 "$out/summary.py"
GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4" cargo test --locked \
  -p gpui-av-gstreamer --features deferred-stop deferred_stop_releases -- --ignored
```

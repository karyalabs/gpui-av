# E28 — Can the caption reader replace fast background polling?

## Question

[E11](../e11-backend/notifications/) kept a 20 ms timer while embedded
captions were enabled. Even with a paused clock, the session ran up
to 50 checks a second. Can we avoid that work while delivering text
on the same frame?

## Design

Compare `1505822` with a demand-driven reader. GPUI's existing
[caption element](../../crates/gpui-av/src/subtitles.rs) asks for text
at render time. Collect samples with the existing zero-timeout pull
on that read. Consult [E27's bounded history](../e27-tracks/) using
the playback position. No new decoder callbacks, worker threads or
renderer changes. The disabled path returns before pulling or reading
the clock.

The Linux session still drains the text sink on bus messages and the
250 ms steady-state safety timer so an unmounted session can reach
end of stream. Loading, buffering, outstanding user seeks and systems
without a working bus signal keep the 20 ms deadline. Other platforms
also keep their existing timer. The Linux timed-cue test freezes the
GPUI test clock and stops dispatching foreground tasks after startup.
It requires a sample to appear and expire while only reading the player.

## Setup

Use one [local remux](fixture.sh) for every process. The
script checks the SHA-256 of the
640×360 H.264/AAC *Big Buck Bunny* sample, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), then uses FFmpeg to copy
both streams into Matroska and add two synthetic timed SubRip lines.
There is a gap between lines. The container differs from plain MP4
runs, so compare only within this series.

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1×, Mesa lavapipe software Vulkan. GStreamer 1.26.2, Rust 1.100.1,
stock gpui-pre 0.3.16. No overlay or GPUI patches. Muted playback
without a sound device, GPU device or HDR panel.

Run the [windowless backend](../../lab/examples/backend.rs) followed
by the [800×530 full player](../../lab/examples/pacing.rs) for each
build. Use new processes in AB, BA, AB, BA order. Check “Orchard”
after three seconds of warmup, “Forest” after ten seconds of measured
playback and again after a 250 ms pause settlement and two seconds
of idle time. Require the paused position to remain within 100 ms.
The full player starts warmup after observing the first submission.
These text checks read the selected cue. They do not inspect pixels.

CPU is process time with one core equal to 100%. RSS is resident memory
at the end of playback and again 500 ms after dropping the player.
Verify its weak handle no longer resolves. The full player keeps an
empty window. Count voluntary context switches on the foreground thread
using Linux `/proc/thread-self/status` across the paused interval.
This includes unrelated event loop work. It is a proxy for wakeups.

The backend measures the Playing event and completion of one paused
seek to four seconds. The full player measures first observed picture,
worst clock offset and 20 paused seeks to a new submission with a
completion event and position within 250 ms. P95 is the 19th sorted
seek in each run. Clock offset does not establish speaker sync.

## [Results](results.jsonl)

Medians of four runs per build and mode. A is the 20 ms baseline
and B collects text on demand.

| Metric | Backend A | Backend B | Full A | Full B |
| --- | ---: | ---: | ---: | ---: |
| CPU % playing | 6.90 | 5.37 | 36.76 | 33.85 |
| CPU % paused | 1.22 | 0.14 | 1.28 | 0.44 |
| Paused voluntary switches in 2 s | 99 | 9 | 223.5 | 134 |
| Active RSS MiB | 81.70 | 81.46 | 187.04 | 185.96 |
| RSS after release MiB | 83.16 | 83.24 | 175.06 | 173.08 |
| Playing event ms | 174.96 | 192.23 | — | — |
| First picture ms | — | — | 565.63 | 565.31 |
| First seek ms | 34.07 | 27.20 | 54.92 | 49.68 |
| Seek p95 ms | — | — | 67.01 | 65.10 |
| Worst clock offset ms | — | — | 37.88 | 27.89 |
| Submitted fps | — | — | 23.75 | 24.00 |

In four ten-second playback windows each backend counted 960
unmounted replacements, zero submissions and zero drops. The full
player submitted 948 pictures with 14 reported drops on A and 958
with one drop on B. Counters can straddle measurement boundaries.
All 160 paused seeks submitted a picture exactly at the requested
timestamp with zero additional drops. Both versions released every
entity. This does not verify subtitle pixels after a paused seek.

Keep the change for the consistent idle savings. Paused CPU and
switches fell in every pair. Active backend CPU also fell in every
pair, though startup to Playing took longer at the median. Active
backend RSS varied in both directions. Full-player RSS fell in all
four pairs, but small variations in memory and frame delivery may
reflect the shared host. Full-player CPU rose in two pairs. The
captioned result still misses 30% and perfect delivery. This change
does not change scheduling for files without enabled subtitles.

## Reproduce

From the E28 checkout with Linux desktop dependencies and a display,
run the following. Both builds use the same lab code.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
d=experiments/e28-captions
clip=$(sh "$d/fixture.sh")
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
root=$(mktemp -d)
mkdir "$root/src"
git archive HEAD | tar -x -C "$root/src"
path=crates/gpui-av-gstreamer/src/session.rs
for build in before after; do
    rev=1505822
    if [ "$build" = after ]; then rev=HEAD; fi
    git show "$rev:$path" > "$root/src/$path"
    (cd "$root/src" && cargo build --release --locked --target-dir "$root/target" -p gpui-av-lab --example backend --example pacing)
    mkdir "$root/$build"
    cp "$root/target/release/examples/backend" "$root/target/release/examples/pacing" "$root/$build"
done
python3 "$d/compare.py" "$clip" "$root/before" "$root/after" > "$root/results.jsonl"
python3 "$d/report.py" < "$root/results.jsonl"
```

For regression testing, generate the separate one-second cue fixture
from [E11](../e11-backend/notifications/) and the track fixture from
[E27](../e27-tracks/). The benchmark file has longer cues.

## Credit

Credit to David Schleef (© 2007), Wim Taymans (© 2008) and GStreamer
contributors for [appsink and its nonblocking sample pull](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/app/gstappsink.c).
Debian's installed `gstreamer1.0-plugins-base` copyright inventory lists
this file under LGPL-2.0-or-later. The session uses that public API and
the existing [E11 bus integration](../e11-backend/notifications/).
No external implementation, codecs or media bundled.

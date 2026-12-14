# E23 — How much work does a paused seek require?

## Question

If a host changes its target several times during one GPUI update, do we
need to flush the decoder for each intermediate value? Does batching hurt
an isolated seek? Can we verify the picture timestamp separately from the
requested position, which the backend can report before a picture arrives?

## Design

The original GStreamer dispatch calls an accurate flushing seek immediately
for every request. Compare keeping one pending target for a paused local
file and submitting the latest target on the next GPUI foreground turn.
Play flushes the target before restarting the clock. A weak reference
allows close to cancel pending work. Playing and network requests keep
immediate dispatch. This extends gpui-av's existing pending target during
loading. It follows the latest-request semantics of our
[AVFoundation backend](../../crates/gpui-av-avfoundation/src/macos/session.rs).
No external code or GPUI patches are involved.

The new optional `Stats::last_frame_pts` is the timestamp of the last
counted picture, independent of the clock and the most recent *decoded*
sample. GStreamer supplies the presentation timestamp of the selected
sample and AVFoundation supplies the output display time. Windows Media
Foundation and web leave the field empty. A raw timestamp can have a
different origin from the public media position. The test below checks
the known file only. It cannot verify screen scanout or audio latency.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800,
Mesa lavapipe software Vulkan, Rust 1.100.1, stock GPUI 0.3.16 and
GStreamer 1.26.2. No overlay or hardware GPU. Muted, no physical audio
device. Same verified 640×360 H.264/AAC *Big Buck Bunny* excerpt,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

AB then BA, two fresh processes per variant per workload. Full controls
at 800×530. After first picture warm up three seconds, measure playback
for ten, pause for 250 ms and measure idle for two seconds. Seek to
4, 12, 2, 10, 7, 1, 11, 5, 9 and 3 seconds twice. In burst mode request
the same target plus 750, 600, 450, 300 and 150 ms first, all within one
update. This is a host API stress test. The shared scrubber already seeks
once on release. It does not generate these bursts on a normal drag.

Measure from before the update to observing a seek event and position
within 250 ms of the target plus a newly counted picture. Poll every
5 ms. Burst mode also waits for a picture within 125 ms of the target.
The comparison script rejects either mode if the observed timestamp
is missing or a frame interval or more away. CPU time includes the
update, waiting for the picture and 50 ms settling before the next
update. This counts work moved to the later foreground task. The return
time of the initial call alone would miss that work.

## Results

[Raw runs](runs.jsonl). Milliseconds per update, 40 observations per row.
Nearest-rank p95. CPU is total process time across threads.

| Requests | Dispatch | Median update return | Median to picture | p95 to picture | Mean CPU | p95 CPU |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 6 | Immediate | 7.672 | 51.65 | 95.15 | 70.17 | 105.94 |
| 6 | Batched | 0.007 | 45.91 | 76.93 | 55.23 | 86.07 |
| 1 | Immediate | 0.907 | 45.81 | 80.91 | 58.88 | 102.42 |
| 1 | Batched | 0.008 | 44.69 | 66.66 | 52.61 | 86.25 |

All 160 final pictures matched the target timestamp exactly. Each row
submitted 40 pictures during the seek phase with zero counted drops.
Intermediate requests superseded before dispatch are never decoded.

Playback **before** the seeks, median CPU as a percentage of one core
and RSS in MiB. Frame totals over two ten-second windows per row.

| Requests | Dispatch | CPU | RSS | Submitted / dropped | Paused CPU | RSS after release |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 6 | Immediate | 38.91% | 170.43 | 475 / 5 | 0.87% | 165.61 |
| 6 | Batched | 43.38% | 171.04 | 473 / 6 | 0.43% | 166.06 |
| 1 | Immediate | 36.30% | 170.62 | 478 / 2 | 0.44% | 165.85 |
| 1 | Batched | 36.52% | 171.13 | 479 / 1 | 0.68% | 166.20 |

## Decision

Batch paused local requests. Mean CPU per burst fell 21% and p95 time
to the final picture fell 19%. The isolated median change was smaller
than one timer interval. Each group spans only two processes. The
pre-seek playback variation illustrates why these runs cannot establish
a playback or memory improvement. The 30% goal remains open.

The measured candidate preceded a guard that clamps position reads while
a target is pending. The real-file test covers clamping, rapid changes,
immediate resume and closing before dispatch for both audio and video.
Native macOS, Windows and browser runtime checks remain pending.

## Reproduce

Run from this revision on Linux. Build the previous GStreamer session
with the same timestamp instrumentation and pacing example as the
candidate. Use separate target directories to avoid sharing binaries.

```bash
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
root=$(mktemp -d)
for tree in immediate batched; do
  mkdir "$root/$tree"
  git archive HEAD | tar -x -C "$root/$tree"
  if [ "$tree" = immediate ]; then
    session=crates/gpui-av-gstreamer/src/session.rs
    git show "5a053eb4f3f83f39ecd46266ae2f6290a1c6d740:$session" |
      sed '/stats.frames_unmounted =/i\        stats.last_frame_pts = inner.shown.as_ref().and_then(|(pts, _)| *pts);' > "$root/$tree/$session"
  fi
  cargo build --release --locked --manifest-path "$root/$tree/Cargo.toml" \
    --target-dir "$root/$tree/target" -p gpui-av-lab --example pacing
done
exp=experiments/e23-seeking
python3 "$exp/compare.py" "$root/immediate/target/release/examples/pacing" \
  "$root/batched/target/release/examples/pacing" > "$root/runs.jsonl"
python3 "$exp/summary.py" < "$root/runs.jsonl"
GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4" cargo test --locked \
  -p gpui-av-gstreamer paused_file_bursts -- --ignored
```

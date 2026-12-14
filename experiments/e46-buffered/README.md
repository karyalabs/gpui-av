# E46 — Does painting the timeline need a synchronous duration query?

For local playback the entire file is buffered. PlayerView asks for
the buffered range whenever it renders the timeline. Previously the
GStreamer session queried duration through playbin on every request,
including for a paused picture.

Keep the last duration sent with media information. Preroll and
DURATION_CHANGED refresh that information. A missing duration still
causes a live query and a new unknown duration clears the previous
value. The response can reflect the old value until the bus message
is processed, just like the duration shown by the player. Only file
URIs reuse it. HTTP and the authentication proxy still issue duration
and buffering queries. Seek clamping, position, QoS, audio output and
all video rendering paths are unchanged.

## Setup and reproduction

Base bee5340 with the same lab instrumentation on both sides. Debian 13,
Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800 at 1×,
Mesa lavapipe software Vulkan, Rust 1.100.1, stock GPUI 0.3.16,
GStreamer 1.26.2. No physical GPU, sound card, HDR screen or overlay.
Use the [E43](../e43-audio/) isolated Linux setup for unmuted sound.
Same SHA-256 checked [Big Buck Bunny](https://www.bigbuckbunny.org/)
640×360 AVC/AAC clip © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Follow [E44](../e44-sound/) for live controls, 800×530 window, 800×450
picture, warmup to the three-second scene and audio verification.
Each fresh process measures ten seconds of active CPU relative to
one core excluding Xvfb, active RSS in MiB, two seconds paused, and
twenty paused seeks. With GPUI_AV_BUFFER_PROBE set, measure 10,000
local buffered range calls after those phases. Each call must return
one complete range. The released RSS sample follows that extra work.

From the E46 revision with the sample present, use two temporary
source copies. Keep the lab identical and change only the backend.
The recorded runs built sequentially in the same checkout with the
range probe. The separate stall diagnostic was added afterward.

```sh
set -eu
d=$(mktemp -d)
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4"
for mode in before after; do
  mkdir "$d/$mode"
  git archive HEAD | tar -xC "$d/$mode"
  if [ "$mode" = before ]; then
    git archive bee5340 crates/gpui-av-gstreamer | tar -xC "$d/$mode"
  fi
  cargo build --locked --release --manifest-path "$d/$mode/Cargo.toml" \
    -p gpui-av-lab --example pacing
  cp "$CARGO_TARGET_DIR/release/examples/pacing" "$d/$mode/player"
done
GPUI_AV_BUFFER_PROBE=1 python3 experiments/e43-audio/measure.py \
  "$d/before/player" --video --candidate "$d/after/player" > "$d/paired.jsonl"
for run in 1 2; do
  "$d/after/player" "$GPUI_AV_CLIP" --boundary-stall
done > "$d/stall.jsonl"
python3 experiments/e46-buffered/report.py "$d"
python3 -m unittest discover experiments/e46-buffered
cargo test -p gpui-av-gstreamer hidden_picture_lifetime -- --ignored
cargo test -p gpui-av-gstreamer bus_wakes_a_paused_seek -- --ignored
```

## [Matched playback](paired.jsonl)

| Median or total count | Query every time | Reuse local duration |
| --- | ---: | ---: |
| Buffered call, wall time | 28.61 µs | 0.036 µs |
| Buffered call, process CPU | 28.63 µs | 0.037 µs |
| Full player CPU | 37.63% | 33.19% |
| Active RSS | 166.33 | 166.81 |
| Paused CPU | 0.62% | 0.48% |
| First picture, ms | 443 | 332 |
| Paused seek p95, ms | 69.99 | 59.26 |
| Peak picture clock difference, ms | 42.74 | 37.25 |
| Released RSS | 162.16 | 161.88 |
| Submissions / intervals | 949 / 961 | 957 / 960 |
| Reported drops | 12 | 3 |

All four pairs had lower CPU. RSS rose in three pairs. One baseline
sample spanned 241 packet intervals. All intervals were accounted for.
Every paused seek (160 total) landed on the target timestamp. Audio
correlations exceeded 0.998 and the offset changed by at most one
sample per run. No physical speaker or scanout claims.

Adopt the simpler local query path for its measured cost per call.
At one call per frame and 24 fps this would directly save about 0.07
percentage points of CPU. The paused tight loop cannot predict contention
in a playing pipeline. The much larger change in full playback CPU may
reflect machine load, scheduling and frame loss. Do not attribute the
whole difference to the cache. No memory win or sustained sub-30% result.

## [Stale starting picture](stall.jsonl)

A foreground stall can produce the same discrepancy as the last E45
stock run. This is a controlled reproduction of the symptom. The
original trial lacks the boundary clock readings to establish cause.

In two separate muted runs with fallback sound, block only GPUI for
180 ms just after a submission reaches three seconds. The pipeline
keeps running. Record the change in reports during the stall, then
start the usual ten-second sample. Reject these diagnostic records
from E44 performance comparisons. Do not add inferred gaps to stats.

| Diagnostic | Run 1 | Run 2 |
| --- | ---: | ---: |
| Picture age at sample start, ms | 195.40 | 199.98 |
| Picture age at sample end, ms | 29.02 | 34.70 |
| Submissions during stall | 0 | 0 |
| Drops reported during stall | 3 | 3 |
| Picture intervals between boundaries | 244 | 244 |
| Active submissions | 240 | 239 |
| Active reported drops | 1 | 2 |
| Intervals unexplained by active counters | 3 | 3 |

The starting picture still has the old timestamp while the starting
drop counter already includes three replacements. Subtracting the two
starting values from the corresponding ending values therefore covers
different periods. In both cases the extra three intervals equal the
losses recorded **before** sampling. The difference in picture age also
explains why the timestamp span is four frames longer than ten seconds.
Keep the old reported totals, the packet audit and both boundary clocks
visible. Do not silently carry losses across the sample boundary.

## Sources

The local metadata policy follows the
[duration query and invalidation guidance](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstutils.c#L2497-L2515)
in GStreamer 1.26.2. The [source notice](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstutils.c#L1-L18)
credits Erik Walthinsen, Wim Taymans, Thomas Vander Stichele and
Jan Schmidt and permits GNU Library General Public License version 2
or later. See [E43](../e43-audio/#credits-and-licenses) for sound
verification and [E35](../e35-accounting/) for packet accounting.
No GStreamer source or binaries copied.

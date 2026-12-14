# E55 — Which stage records a missing picture?

[E54](../e54-stock/) identified losses with the original MP4 but only
saved a total. Those rows cannot be attributed retroactively. Split
fresh observations at the measurement points already used in
[E35](../e35-accounting/). No new per-frame timer, decoder probe,
queue or wakeup. No change to the lateness policy.

## Reading the counters

`player.stats().frame_drops` returns an optional `FrameDrops`. GStreamer
supplies a session total per category. Other backends return None.
Its `total()` matches the same snapshot's `frames_dropped`. Subtract
snapshots from the same session for interval counts.

- Decoder, orientation and conversion are upstream GStreamer QoS
  reports, only attributed for a single known video stream. Sink
  counts come from our video appsink. Each stage has its own counter.
  A successful flushing seek resets previous readings and retains
  accumulated totals.
- Copy means a failed map, conversion or image copy. Replaced means
  a pending picture was superseded before consumption. This can happen
  when GPUI is busy or multiple samples arrive close together.
  Repeated known timestamps do not count. The separate
  `frames_unmounted` counter covers replacements entirely offscreen.
- These are observation points. A slow CPU, a stalled event loop or
  delayed input can affect several stages. Bus messages can arrive
  outside a sample window and some plugins omit reports. Neither
  presentation nor physical display timing can be inferred from a
  zero drop count alone.

## Protocol

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb at
1280×800 and 1×, Mesa lavapipe, GStreamer 1.26.2, Rust 1.100.1 and
stock GPUI 0.3.16. Same SHA-256 verified 640×360 MP4. Full 800×530
player, live controls, no overlay, hardware GPU or physical speakers.
See [E43](../e43-audio/) for setup and [E45](../e45-sampling/) for
packet and sound validation. Baseline binary from 72501fa, the same
production code as b27ab02. Four pairs (ABBA twice). Three seconds
warmup, ten active, two paused, twenty paused seeks. CPU is process
time in percent of one core. RSS is in MiB.

The separate stress trials check the counters. First block only GPUI's
foreground thread for 250 ms four seconds into the interval, with
monitored audio running. Then suspend the whole child process for
800 ms seven seconds after launch, twice, using E35's muted protocol.
Finish with a second foreground block. The durations and audio routes
differ. Do not rank the cases by CPU or by number of losses.

```bash
set -eu
bash scripts/fetch-real-clips.sh --sample
d=$(mktemp -d)
mkdir "$d/base"
git archive b27ab02 | tar -xC "$d/base"
export CARGO_TARGET_DIR="$PWD/target" GSETTINGS_BACKEND=memory
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
(cd "$d/base" && cargo build --locked --release -p gpui-av-lab --example pacing)
cp target/release/examples/pacing "$d/before"
cargo build --locked --release -p gpui-av-lab --example pacing
cp target/release/examples/pacing "$d/after"
e=experiments/e55-drops
python3 experiments/e43-audio/measure.py "$d/before" --video --candidate "$d/after" > "$d/stock.jsonl"
python3 "$e/diagnose.py" run "$d/after" > "$d/controls.jsonl"
python3 experiments/e45-sampling/audit.py "$d/stock.jsonl"
python3 "$e/diagnose.py" "$d"
python3 -m unittest discover -s "$e"
```

## Normal playback

[Four matched pairs](stock.jsonl). Medians except totals.

| Metric | Original | Diagnostics |
| --- | ---: | ---: |
| Active CPU % | 43.92 | 35.68 |
| Active RSS MiB | 166.79 | 167.08 |
| First picture ms | 503 | 459 |
| Paused CPU % | 0.467 | 0.484 |
| Seek p95 ms | 60.28 | 65.48 |
| Peak picture clock difference ms | 67.46 | 38.50 |
| Released RSS MiB | 162.02 | 162.16 |
| Submitted / intervals | 932/960 | 956/960 |
| Reported losses | 28 | 4 |

All 160 seeks were exact and the soundtrack offset was stable in
every run. All four losses in the new build were pending picture
replacements. Two baseline runs account for 24 of its 28 drops.
Host load varies substantially. These counters add bookkeeping,
so do not interpret these short runs as a CPU optimization.

## Controlled stalls

[All attempts](controls.jsonl). No copy or conversion failures. All
four rows reconcile with 240 packet intervals each and all 80 seeks
showed the target timestamp. Counts cover the full ten seconds,
including any unrelated stalls outside the injected delay.

| Stall | CPU % | RSS MiB | Submitted | Decoder | Orientation | Sink | Replaced |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Foreground | 36.16 | 167.00 | 233 | 0 | 0 | 0 | 7 |
| Process | 48.96 | 169.61 | 205 | 20 | 5 | 3 | 7 |
| Process | 33.84 | 169.96 | 213 | 20 | 3 | 1 | 3 |
| Foreground | 34.19 | 167.59 | 230 | 0 | 0 | 0 | 10 |

Keep separate counters for normal and stressed playback. Investigate
the time between sample arrival and paint before changing queue depth
or the sink deadline. A replacement can reflect either a late draw
or closely spaced arrivals. Track clock drift alongside delivery.

## Attribution

This extends gpui-av's own handoff and [E35 QoS accounting](../e35-accounting/#credit).
Credit the GStreamer contributors for the
[decoder](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/video/gstvideodecoder.c#L3197-L3256),
[transform](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/libs/gst/base/gstbasetransform.c#L2074-L2125)
and [sink](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/libs/gst/base/gstbasesink.c#L4056-L4070)
messages (LGPL-2.0-or-later, verified source notices in E35).
See [E43](../e43-audio/#credits-and-licenses) for sound verification.
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No third-party implementation or media bundled.

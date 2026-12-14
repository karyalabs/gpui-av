# E41 — Can late conversion and a shorter queue work together?

[E14](../e14-planar/) keeps I420 until a picture is needed. This
avoids an extra packed image copy during visible playback and can skip
conversion entirely while unmounted. [E20](../e20-memory/) limits
the separate upstream queue to one buffer on qualifying local SD AVC
video. It blocks the producer when full. A shorter queue can also
leave less time to recover from a scheduling delay. Compare both
features together against the current shipping path. This trial
cannot attribute changes to either feature individually.

## Reproduce

Base f0e2871, Debian 13, Xeon Platinum 8573C, four CPU cores of quota,
16 GiB, Xvfb 1280×800 at 1×, Mesa lavapipe software Vulkan, Rust
1.100.1, GStreamer 1.26.2 and stock GPUI 0.3.16. No overlay, graphics
hardware, physical sound device or HDR display. Warm shader cache,
muted playback with system fallback audio. Verified 640×360 H.264/AAC
[Big Buck Bunny](https://www.bigbuckbunny.org/) excerpt © Blender
Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

```sh
set -eu
bash scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
out=$(mktemp -d)
cargo build --release --locked -p gpui-av-lab --example backend --example pacing
cp target/release/examples/backend target/release/examples/pacing "$out/"
cargo build --release --locked -p gpui-av-lab -p gpui-av-gstreamer \
  --features gpui-av-gstreamer/short-queue,gpui-av-gstreamer/planar \
  --example backend --example pacing
python3 experiments/e11-backend/compare.py "$out/backend" target/release/examples/backend > "$out/backend.jsonl"
python3 experiments/e35-accounting/compare.py "$out/pacing" target/release/examples/pacing > "$out/player.jsonl"
python3 experiments/e41-combined/summary.py "$out"
```

Fresh processes, three seconds warmup, ten seconds active, two
seconds paused, one paused seek without a window or 20 with controls.
RSS in MiB at the end of active playback and again 500 ms after
release. Process CPU as a percentage of one core, excluding Xvfb.
Report medians across four trials per build except counts, which
are totals. Keep the two deliberate 800 ms process stalls per build
separate from uninterrupted playback. [E35](../e35-accounting/)
counts video packet timestamps between sampled endpoints. A zero
residual means the span matches submissions plus reported losses.
No scanout or physical A/V sync measurement.

## Windowless backend

[Raw trials](backend.jsonl). The session decoded continuously without
a view. Both builds recorded 960 unmounted replacements, no drops,
no copies and no submissions. No displayed images to check for sync.

| Metric | Default | Both options |
| --- | ---: | ---: |
| Active CPU | 4.51% | 3.56% |
| Active RSS | 66.07 | 62.16 |
| Time to Playing, ms | 167.73 | 198.34 |
| Paused CPU | 0.33% | 0.23% |
| Paused seek, ms | 56.33 | 26.42 |
| Released RSS | 68.48 | 63.59 |

Active CPU and RSS fell in all four pairs. The median within-pair
changes were −1.44 CPU points and −3.91 MiB. Baseline CPU varied
widely, reaching 9.96% on the first run. Startup split two pairs
each way. It is measured from entity creation to Playing.

## Full stock player

[Raw trials](player.jsonl) at 800×530 with visible controls and
an 800×450 picture. A separate diagnostic run with
`GPUI_AV_GSTREAMER_STATS=1` confirmed queue depth 3 → 1 and I420
in system memory at appsink.

| Metric | Default | Both options |
| --- | ---: | ---: |
| Active CPU | 33.13% | 32.07% |
| Active RSS | 170.04 | 165.92 |
| Submitted / expected | 957 / 960 | 960 / 960 |
| Reported drops | 3 | 0 |
| First picture, ms | 394.02 | 388.32 |
| Maximum sampled clock offset per run, ms | 36.17 | 30.26 |
| Paused CPU | 0.58% | 0.53% |
| Paused seek p95 per run, ms | 50.36 | 55.44 |
| Released RSS | 165.91 | 161.26 |

The median of each CPU column hides a reversal. The candidate used
more CPU in three of four pairs, with a median paired increase of
1.70 points. It won by 6.68 points in the pair where the default
lost three frames. Active RSS fell in every pair, by a median of
4.02 MiB. Both builds submitted 80 exact seek pictures without drops.

The separate stalls produced 432/480 submissions and 48 drops by
default, 431/480 and 49 drops with both options. Every timestamp
span balanced. All 40 seek pictures per build were exact. Exclude
the stalled CPU measurements from the 30% goal.

Keep both switches optional. The windowless memory benefit is real
on this host, but visible CPU and seeking do not justify defaulting
to the combination. No change to the default playback path.

## Credits

The late conversion strategy credits Daniel Bohan Zhu's
[gpui-media](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/planes.rs)
(Apache-2.0 option) and Mohamed A.'s
[Alhazen](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/src/output.rs)
(Apache-2.0, Copyright 2026 Mohamed A.) for format preferences.
[E14](../e14-planar/#credit-and-licensing) records GStreamer converter
sources and notices. Credit Wim Taymans, Erik Walthinsen and the
GStreamer contributors for the LGPL playback and queue elements
linked in [E20](../e20-memory/#attribution). No external code copied.

## Repeat and decision

A second [backend](repeat/backend.jsonl) and [full player](repeat/player.jsonl)
series used the same binaries. Run `python3 experiments/e41-combined/summary.py`
with the verified sample present to audit both series and pool them.
Use `python3 -m unittest discover experiments/e41-combined` for audit tests.

| Eight pairs per mode | Default | Both options | Pairs lower |
| --- | ---: | ---: | ---: |
| Backend active CPU | 4.07% | 3.56% | 6 |
| Backend active RSS | 66.23 | 62.15 | 8 |
| Backend paused CPU | 0.15% | 0.18% | 4 |
| Backend Playing, ms | 161.02 | 171.02 | 4 |
| Backend seek, ms | 33.85 | 26.69 | 4 |
| Backend released RSS | 68.41 | 63.70 | 8 |
| Visible active CPU | 33.80% | 29.59% | 4 |
| Visible active RSS | 170.04 | 165.82 | 8 |
| Visible first picture, ms | 408.64 | 415.19 | 4 |
| Visible paused CPU | 0.49% | 0.48% | 6 |
| Visible seek p95 per run, ms | 54.58 | 62.71 | 3 |
| Visible maximum clock offset per run, ms | 34.73 | 28.55 | 5 |
| Visible released RSS | 165.86 | 159.76 | 8 |

Repeat visible CPU measured 33.88% vs 29.25%, reversing the first
series' paired trend. The combined candidate stayed below 30% in
five of eight visible trials. Its three other trials reached 31.44%,
32.70% and 37.52%. The default lost 17 of 1,920 pictures across
both series, the candidate zero. All 160 seek pictures per build
matched. The pooled deliberate stalls lost 98 of 960 per build.
Windowless replacements totaled 1,920 vs 1,919 with one reported
candidate drop. These are different workloads.

The reproducible gain is lower memory. Offer `gstreamer-low-memory`
on gpui-av-player and gpui-av-platform as an opt-in shortcut for the
two tested features. Leave default behavior unchanged. Verify on
more systems and test seek latency before broadening the policy.

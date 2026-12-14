# E51 — Can the app respond during the first plugin scan?

GStreamer already initialized on a worker. When a player opened too
soon, its synchronous API lookup waited on the same OnceLock while the
worker scanned plugins. On Windows in [E40](../e40-native/) the audio
fallback took almost 40 seconds to report a 20-second timeout.

Let the fallback chain await loader completion on GPUI's executor. The
loader closes one shared channel to wake all waiters. A player keeps
only the latest commands and mount state. Closing it cancels its waiter.
The next attempt reports initialization errors through the existing
fallback rules. A direct cold GStreamer open uses the same machinery
and can now report a failure asynchronously. Warm opens need no waiter.
If thread creation fails the old synchronous lookup is still available.
Explicit availability and version queries can still block.

## Protocol

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1×, Rust 1.100.1, GStreamer 1.26.2, stock GPUI 0.3.16. Compare
70988b8 with the same probe against this change. Each process writes a
fresh private plugin registry. Filesystem caches can stay warm. Run
ABBA twice on the SHA-256 checked 640×360 H.264/AAC sample. Use the muted
audio-only route to isolate the startup wait, with no speakers or video.

Start the clock just before constructing the player, after platform
initialization starts the worker. Measure return from construction,
return from play and the first foreground poll separately. Later gaps
include a requested 20 ms sleep. The Playing event measures playback
state, not acoustic output. After Playing, allow three seconds to settle
and sample ten seconds of playback, two seconds paused, a paused seek
to four seconds and process RSS 500 ms after dropping the player.
CPU is process time as a fraction of one core during each interval.
It excludes the startup scan. RSS includes process-wide caches.

```bash
set -euo pipefail
bash scripts/fetch-real-clips.sh --sample
d=$(mktemp -d)
mkdir "$d/base"
git archive 70988b8 | tar -x -C "$d/base"
cp lab/examples/backend.rs "$d/base/lab/examples/"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export CARGO_TARGET_DIR="$d/target" GSETTINGS_BACKEND=memory
(cd "$d/base" && cargo build --release --locked -p gpui-av-lab --example backend)
cp "$d/target/release/examples/backend" "$d/before"
cargo build --release --locked -p gpui-av-lab --example backend
cp "$d/target/release/examples/backend" "$d/after"
e=experiments/e51-loader
python3 "$e/measure.py" "$d/before" "$d/after" > "$d/cold.jsonl"
python3 "$e/measure.py" "$d/cold.jsonl"
python3 -m unittest discover -s "$e"
```

## Credits and licensing

The implementation extends gpui-av's own command replay. The smol-rs
contributors' [async-channel 2.5.0](https://docs.rs/crate/async-channel/2.5.0/source/src/lib.rs)
provides channel closure on last sender drop (Apache-2.0 OR MIT).
Zed Industries and contributors provide [GPUI tasks](https://docs.rs/crate/gpui-pre/0.3.16/source/src/executor.rs)
(Apache-2.0). See the GStreamer developers'
[initialization](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gst.c)
(LGPL-2.0-or-later) and [registry configuration](https://gstreamer.freedesktop.org/documentation/gstreamer/running.html).
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No third-party code or media copied into this experiment.

## Cold registry results

[Medians across four pairs](cold.jsonl). The paired column takes the
median of the four within-pair differences, after minus before.

| Metric | Before | After | Paired change |
| --- | ---: | ---: | ---: |
| Construct player µs | 1,008,980 | 62 | −1,008,930 |
| Play returned µs | 1,009,071 | 75.5 | −1,009,014 |
| First foreground poll ms | 1,010.76 | 2.22 | −1,007.61 |
| Longest later polling gap ms | 21.09 | 27.29 | +6.10 |
| Poll count | 8 | 46 | +38.5 |
| Playing event ms | 1,157.88 | 933.67 | −36.96 |
| Active CPU % | 8.96 | 2.37 | −3.56 |
| Active RSS MiB | 55.36 | 55.86 | +0.16 |
| Paused CPU % | 0.18 | 0.16 | −0.14 |
| Seek ms | 8.41 | 7.08 | −4.33 |
| Released RSS MiB | 55.67 | 56.15 | +0.21 |

All four construction waits fell from 605–1,426 ms to 27–106 µs.
The old probe could only begin polling after plugin discovery. The
new probe sees more of startup, including one 157 ms gap. Pipeline
creation still runs on the foreground thread. Playing came sooner in
three pairs but took 328 ms longer in the first. Active CPU varied
from 1.11 to 18.16% on the baseline alone. Do not attribute a steady
CPU saving to this change. Active RSS rose in every pair. All eight
runs advanced ten seconds, produced zero pictures and passed pause,
seek and release checks. Keep the change for responsiveness.

## Visible playback with sound

[Four pairs](video.jsonl), ordinary registry, Mesa lavapipe, stock GPUI
image presenter and controls, no overlay. The baseline is the stock
E50 binary from 8546319 (same default code as 70988b8). Run the above
build steps with 8546319, example pacing and binary pacing. Use
[E43's private PulseAudio monitor](../e43-audio/#credits-and-licenses)
and [E44's visible protocol](../e44-sound/).

```bash
GPUI_AV_GSTREAMER_STATS=1 python3 experiments/e43-audio/measure.py \
    "$d/before" --video --candidate "$d/after" > "$d/video.jsonl"
python3 experiments/e45-sampling/audit.py "$d/video.jsonl"
```

| Metric | Before | After |
| --- | ---: | ---: |
| CPU % | 40.27 | 37.01 |
| RSS MiB | 166.98 | 166.92 |
| First picture ms | 497.34 | 389.31 |
| Paused CPU % | 0.517 | 0.574 |
| Seek p95 ms | 60.88 | 82.40 |
| Peak picture clock difference ms | 65.27 | 41.96 |
| Released RSS MiB | 162.55 | 162.41 |
| Submitted / intervals | 949/959 | 953/960 |
| Drops | 10 | 7 |

All four pairs passed the E45 audit. First picture came sooner and
paused CPU rose in every pair. Two pairs improved seek p95 and two
regressed. All 160 seeks were exact. The captured soundtrack shifted
by at most one sample between checkpoints. No evidence about physical
output latency. The CPU target remains open. The loader changes no
per-frame work, so repeat before attributing steady-state differences.

# E67 — What delays the first picture on macOS?

A stock GPUI window once stayed black while the first three audio cues
played. Does AVFoundation lack a frame, or does the window wait to draw?
Can an unfocused but visible window play? Does observing the window
through ScreenCaptureKit change the answer?

## Setup

The base is gpui-av `bcecad5ad7b5cb07a1a66e9c6e58acdd1213cd06`,
Rust 1.100.1, stock registry GPUI 0.3.16, debug builds on an M4 Max
MacBook Pro running macOS 27.3 (26C60). The main display was the
built-in Liquid Retina XDR. Both players use the same muted local
H.264/AAC file. Generate it with the [cue recipe](../../docs/desktop-release.md#picture-and-sound-cues)
from Big Buck Bunny © 2008 Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
The tested sync.mp4 had SHA-256
`b45eb5688f369d4df52a06dbb8e415bc9e3d8de34ff45939ac5601cfd2b84133`.
Encoder versions can change the bytes. No media is checked in.

From the repository root with Xcode and Python 3 installed, run the
following in Bash. Use an unlocked desktop with room for the panel
and window. The observer needs screen recording and accessibility access.
If macOS prompts, stop the run and resolve permissions before measuring.
The probe clicks only an exposed test title bar in focus trials. It
never requests app activation. Keep other windows still during a batch.

```sh
set -eu
d="$PWD/experiments/e67-macos-startup"
clip="$PWD/sync.mp4"
test -s "$clip"
work=$(mktemp -d)
mkdir "$work/src"
git archive bcecad5 Cargo.toml Cargo.lock crates lab rust-toolchain.toml LICENSE |
    tar -x -C "$work/src"
cd "$work/src"
git apply "$d/instrument.patch"
export CARGO_TARGET_DIR="$work/build"
cargo build --locked -p gpui-av-platform --example play
cd "$work"
cp build/debug/examples/play gpui
swiftc -swift-version 5 "$d/native.swift" -o native
swiftc -swift-version 5 "$d/probe.swift" -o probe2
bash "$d/run.sh" "$clip"
python3 "$d/report.py" results measurements.csv
```

To recompute the reported statistics without replaying, run
`python3 report.py measurements.csv` here. All times are milliseconds
from immediately before launching each process. The summary prints
sample count, median, nearest-rank p95 and maximum. With ten samples
the p95 is the maximum. Missing observations are empty, never zero.

## What the probes measure

- Every trial starts a new process. “First” is the first execution of a
  fresh copy of the binary. “Warm” reuses that file. The OS, media and
  filesystem caches stay intact. This is a proxy for cold launch, with
  time before main reported separately. Batches 1–5 start with capture
  on, batches 6–10 reverse the order in the background pair.
- `main`, `open`, `created` and `opened` mark program entry, starting the
  source, creation of the native player and return to the caller.
  `ready` and `clock` are the first observed ready item and positive
  position. The 20 ms main-thread poll records gaps above 45 ms.
  A long interval includes scheduling and framework work and cannot
  identify a blocking function by itself.
- `available` is the first positive AVPlayerItemVideoOutput availability
  poll. It can be empty if paint already took the first buffer.
  `paint` is entry into the video session's paint method, `decoded`
  is the first successful pixel buffer copy, `surface` its submission
  to GPUI and `request` the first element animation frame request.
  None is a hardware decoder timestamp. The direct Swift comparison
  uses AVPlayerLayer's `isReadyForDisplay` (`layer`).
- `hidden` records a GPUI render with visibility false. `visible` and
  `occluded` come from GPUI visibility changes or the Swift window's
  AppKit occlusion state. The observer separately records window order
  and frontmost app. The opaque panel comes down at `reveal`, about
  six seconds after launch. Focus can follow the first draw.
- `capture` is the stream startup callback. `picture` is the first
  nonblack center region of the window stream, timed by its presentation
  timestamp mapped to wall time. The probe samples green every eight
  pixels over the middle half of each axis at 480×270 and requires a sum
  above 5,000. This excludes the Loading label. An independent window
  capture can contain a picture behind an opaque panel. Neither this
  nor a surface submission measures light leaving the physical display.
- `modal` and `ax_unknown` count positive and unreadable focused-window
  modal attributes sampled roughly every 200 ms. No dialog is answered.
  Short prompts or system overlays can escape detection. Startup trials
  terminate the test child after the observation period. Separate
  lifecycle tests exercise orderly shutdown.

## Results on 2026-12-14

[Measurements](measurements.csv) cover 80 independent processes. Each
cell gives median / p95 / maximum in ms. The last column has half as
many observations because the other half ran without a capture stream.

| Player and window | Runs | First surface or native layer | First captured picture |
| --- | ---: | ---: | ---: |
| GPUI first execution, background | 10 | 851 / 1079 / 1079 | 944 / 1172 / 1172 |
| GPUI warm, background | 10 | 305 / 320 / 320 | 390 / 396 / 396 |
| GPUI warm, focus click | 10 | 314 / 328 / 328 | 400 / 408 / 408 |
| GPUI warm, covered | 10 | 6032 / 6052 / 6052 | 6073 / 6074 / 6074 |
| Native first execution, background | 10 | 308 / 583 / 583 | 307 / 804 / 804 |
| Native warm, background | 10 | 259 / 278 / 278 | 739 / 745 / 745 |
| Native warm, focus click | 10 | 260.5 / 293 / 293 | 745 / 747 / 747 |
| Native warm, covered | 10 | 298 / 311 / 311 | 284 / 392 / 392 |

All 80 players reached readiness and advanced. All 40 streams obtained
a picture. No visible GPUI launch out of 30 took six seconds. The
combined first surface times were 318 / 970 / 1079 ms from launch and
192.5 / 220 / 230 ms from opening. Most of the first execution penalty
preceded main (median 543 ms vs 7 ms warm). Warm uncovered surface
medians were 317.5 ms with capture and 298.5 ms without. Focus preceded
the first surface in 8 of 10 click trials and layer readiness in 5 of 10.
The capture pipeline can join late. Independently sampled native layer
readiness can also lag an early picture. These measures cannot rank the
two presenters by physical display latency.

**Why the controlled delay occurs.** All ten covered GPUI windows
reproduced the symptom, including five without capture. Ready, available
and advancing clock had medians of 329.5, 339 and 434 ms and maxima of
349, 371 and 474 ms. The largest covered polling gap was 92 ms (107 ms
across GPUI). The first session paint waited until the panel came down.
GPUI submitted a surface 24 / 33 / 33 ms after reveal and capture saw
a picture 54 / 69 / 69 ms after reveal. The native layer could supply
pixels to a window stream behind the panel.

Stock gpui-pre-macos 0.3.16 in `src/window.rs` checks occlusion in
`start_display_link` and stops or restarts the display link in
`window_did_change_occlusion_state`. The [video element](../../crates/gpui-av/src/element.rs)
checks visibility before painting and requesting another frame.
The [AVFoundation session](../../crates/gpui-av-avfoundation/src/macos/session.rs)
takes the buffer during paint. This explains the controlled delay
without a decoder timeout, a six-second main-thread stall or a need
to activate the window.

**Limits.** The [36 pilot runs](pilot.csv) used a smaller panel that
did not reliably cover GPUI. One background launch never appeared in
the on-screen list during 2.59 s. A buffer was available and the clock
advanced without a paint. The pilot is excluded from the table.
Across the final trials no sampled modal was positive and one sample
was unreadable. There is no timestamp linking the earlier Music prompt
to the earlier missed flashes. That launch lacked visibility data.
Occlusion explains a reproducible case, but the historical cause remains
open. Preserve the existing activation and rendering behavior.

## Independent stock checks

The uninstrumented lab played the generated tier A 1080p60 H.264
clip with the AVFoundation surface presenter. The [lab output](benchmark.json)
shows 3,562 frames in 59.51 s at 59.86 fps, zero drops, 12.06 ms
maximum clock drift, 44.29% CPU and 111.5 MB memory. Startup was
197.82 ms and seek took 91.63 ms. The previous run on this machine
reported 3,558 frames in 59.50 s, zero drops, 13.93 ms drift, 44.08%
CPU and 112.6 MB. Startup was 192.74 ms and seek took 91.73 ms.
These are single runs. CPU and memory were measured separately from
the short launch trials. A preliminary lab build shared instrumented
Cargo artifacts and was excluded.

The [cue timestamps](cues.csv) are elapsed times from the packaged
player test observer, with differences rounded to the nearest ms.
Each onset is the first above-threshold sample after a gap longer
than 500 ms. See the [device retest](../../docs/desktop-release.md#macos-retest-at-bcecad5)
for the thresholds, fixtures, cleanup checks and limitations.

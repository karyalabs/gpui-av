# E11 — What does playback cost without a video element?

Can the decoder keep time and retain a seekable picture without preparing
a display image on every frame? Does this affect a visible player?

## Method

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, GStreamer 1.26.2,
Rust 1.100.1, gpui-pre 0.3.16. Xvfb and Mesa lavapipe (software Vulkan),
no physical GPU, audio device or HDR display. The same SHA-256 checked
640×360 24 fps H.264/AAC sample of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), muted in all runs.

Four fresh processes per build in AB, BA, AB, BA order. Three seconds
warmup then ten seconds sampling. CPU is process time relative to one
core. RSS includes system libraries and GPUI. The backend probe starts
the platform without opening a window. The visible probe uses the stock
image presenter and complete 800×530 PlayerView without an overlay.
Presented counts pictures submitted for painting, not scanouts.

## Results

[Windowless](backend.jsonl) medians, same decoder and video enabled.
The candidate holds one owned GStreamer sample until the picture is
needed. Visible frames still prepare on the streaming thread. Deferring
every frame to the UI thread performed poorly in [E9](../e9-renderer/README.md).

| Metric | Original | On demand while unmounted |
| --- | ---: | ---: |
| Copies into GPUI images over process lifetime | 312 | 0 |
| Playback CPU % | 6.76 | 6.43 |
| Playback RSS MiB | 69.10 | 66.20 |
| Time to Playing event, ms | 167.27 | 169.50 |
| Paused CPU % over two seconds | 0.86 | 1.36 |
| Paused seek to completion event, ms | 43.88 | 42.34 |
| RSS 500 ms after entity release, MiB | 70.37 | 68.14 |

The memory saving and zero copies are repeatable. CPU varied widely
(including a 24.71% original run), so this does not establish a CPU win.
Paused CPU increased in this series. Startup and seek time measure
events, not first paint. The probe checks that the entity is gone.
Post-release RSS can include allocator caches and loaded libraries.
The video still decodes. Select audio-only explicitly to avoid that cost.
Unmounted means the element left the layout or has no area. Covering
a visible window is a separate case.

[Full controls](visible.jsonl) moved from 39.12% to 40.14% CPU,
187.69 to 186.20 MiB, 23.95 to 23.75 fps and 0.5 to 2 median drops
per ten seconds. Both builds dropped seven frames in total across
40 seconds each. No visible performance win established. The 30%
target and frame parity remain open. These first comparisons preceded
a lock release ordering cleanup and sharing one fallback mount guard
across simultaneous views.

## Repeat

Use an archive of 20edbd7 with only lab/examples/backend.rs added for
the baseline. Build each tree separately, saving both binaries before
switching. Set DISPLAY to a dedicated Xvfb display and SERVER_PID to
its PID. The commands below run from the candidate repository root.

```sh
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
cargo build --locked --release -p gpui-av-lab --example backend --example pacing
# Save each tree's target/release/examples/{backend,pacing} under /tmp/{old,new}/
python3 experiments/e11-backend/compare.py /tmp/old/backend /tmp/new/backend
python3 experiments/e2-gstreamer/frame-pacing/compare.py /tmp/old/pacing /tmp/new/pacing --controls --x-server-pid "$SERVER_PID"
cargo run --release --locked -p gpui-av-lab --example remount -- "clips/real/Big Buck Bunny.mp4"
```

Pass `--audio` to the backend comparison for audio-only. The remount
probe removes a playing element, checks the clock advances with no
presentation, seeks while paused and requires exactly one new picture
on return before playback resumes. It checks presentation counts and
position, not pixel identity.

## Sources

Independent Rust implementation using GStreamer's
[appsink ownership contract](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/app/gstappsink.c)
(© 2007 David Schleef, 2008 Wim Taymans) and
[GstSample](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstsample.c)
(© 2011 Wim Taymans). Both files declare LGPL-2.0-or-later. No GStreamer
source or binaries included. The local system supplies the runtime.

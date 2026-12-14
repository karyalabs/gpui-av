# E66 — Can a paused video sleep until a bus message or a command?

[E43](../e43-audio/) eliminated periodic checks for local audio-only
sessions with a Linux GStreamer bus watcher. Video retained a 250 ms
timer for detecting truncated playback, checking headers and collecting
text. Test suspending it only after a local video settles in PAUSED,
without buffering, active text, pending seek or a request to play.

While parked, race bus readiness against closure of a one-shot channel.
A command can drain state messages synchronously, so waiting only for
the bus risks missing the transition back to active checks. Polling,
flushing a seek or applying a track closes the sender. Drop the strong
session reference before awaiting either signal. No new thread, frame
callback, audio path or change to the playing deadline. Keep the 20 ms
fallback without a working watcher, including on other platforms.

## Setup

Compare 307615d with only the session implementation replaced.
Both builds sample voluntary foreground switches from Linux
`/proc/thread-self/status` during two seconds of pause after settling
for 250 ms. The count includes the measurement wait and unrelated
scheduling. Compare four windowless pairs in ABBA ABBA order and eight full-player pairs
with reversed labels for the repeat. Three
seconds warmup, ten seconds active, two paused, seek and sample memory
500 ms after release. The windowless backend mutes audio and seeks once.
The full player uses visible controls at 800×530, a monitored private
PulseAudio output and twenty paused seeks. Median process CPU in percent
of one core, median resident memory and times, total frame counts.

Debian 13, Intel Xeon Platinum 8573C, four-core quota, 16 GiB,
Xvfb 1280×800, software Vulkan, GStreamer 1.26.2, stock GPUI 0.3.16,
Rust 1.100.1, release opt-level 2 and 64 codegen units. No overlay.
Verified 640×360 24 fps H.264/AAC MP4 in every run.

## Result

| Median or total | Windowless timer → bus | Full timer → bus |
| --- | ---: | ---: |
| Paused voluntary switches | 9 → 1 | 133 → 126 |
| Paused CPU (%) | 0.187 → 0.043 | 0.527 → 0.724 |
| Active CPU (%) | 5.93 → 4.50 | 38.67 → 41.09 |
| Active RSS (MiB) | 66.16 → 66.12 | 166.76 → 167.06 |
| Playing / first picture (ms) | 192 → 164 | 491 → 461 |
| Seek / seek p95 (ms) | 33.89 → 27.59 | 67.67 → 69.20 |
| Max clock drift (ms) | — | 39.42 → 81.57 |
| RSS after release (MiB) | 67.99 → 67.97 | 160.21 → 160.31 |
| Submitted pictures | 0 → 0 | 1,909/1,920 → 1,886/1,920 |
| Drops | 0 → 0 | 11 → 34 |

Keep the production timer. Every windowless candidate took just
one voluntary switch during pause. Full-player drift increased in
all eight pairs and drops increased in both series. All 320 seeks
were exact. The change targets paused sessions, so these differences
during playback need independent confirmation before attributing
them to scheduling. The prototype passed nine GStreamer session
tests including paused seeks, resume, tracks, captions and looping.

### Empty GPUI control

Run `bash experiments/e66-paused/control.sh` to repeat control.txt.
Each row gives window presence, view renders, voluntary switches and
process CPU percent over two seconds after a one-second warmup.
There is no player or backend. Four runs without a window took one
switch each (median 0.156% CPU). An empty visible 800×530 window took
124–127 switches (median 0.503% CPU) with **zero** view renders.
One empty-window reading reached 2.10%. The distribution overlaps
the parked player. A switch count is neither a repaint count nor a
measure of CPU consumed by controls. These figures describe Xvfb only.

Compare Zed Industries' [GPUI 0.3.16 X11 refresh loop](https://docs.rs/crate/gpui-pre-linux/0.3.16/source/src/linux/x11/client.rs)
(Apache-2.0, `update_refresh_loop` and `start_refresh_loop`). A visible
window schedules periodic refresh even when its view remains clean.
The control uses Paul Colomiets' [cpu-time 1.0.0](https://docs.rs/crate/cpu-time/1.0.0/source/Cargo.toml)
(MIT or Apache-2.0). No GPUI patch was applied.

## Reproduction

Use the [E43 dependencies](../e43-audio/) with a virtual display and
no physical sound devices. From this revision run the following.

```sh
bash scripts/fetch-real-clips.sh --sample
bash experiments/e66-paused/run.sh
python3 experiments/e66-paused/report.py
```

The final command audits committed runs with [E45](../e45-sampling/).
The benchmark script writes a separate temporary directory for new
measurements. No media is committed.

## Credits

* [Big Buck Bunny](https://www.bigbuckbunny.org/) © 2008 Blender Foundation,
  [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
* Extends [E11 bus notifications](../e11-backend/notifications/)
  with the GStreamer contributors' [GstBus poll descriptor](https://gstreamer.freedesktop.org/documentation/gstreamer/gstbus.html#gst_bus_get_pollfd)
  (LGPL-2.0-or-later, system library). Uses the existing smol-rs
  [async-channel](https://github.com/smol-rs/async-channel) and
  [futures-lite](https://github.com/smol-rs/futures-lite) packages
  (MIT or Apache 2.0).
  Original scheduling logic. No third-party source incorporated.

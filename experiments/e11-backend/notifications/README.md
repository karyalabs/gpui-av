# Can GStreamer wake the session instead of polling 50 times per second?

On Linux, observe the playbin bus descriptor. A message wakes the existing
GPUI task and it drains the bus in the same order as before. Neither read
nor write the descriptor. Register a duplicate without changing the flags
on GStreamer's file description. Close it with the task.

Keep a 250 ms safety check in steady state for non-bus events such as
an unexpectedly short video track. Keep the 20 ms deadline while loading,
buffering, seeking or polling for subtitle samples. If the runtime lacks
the symbol, registration fails or readiness reports an error, fall back
to the original timer. Other platforms retain the timer. The video sink
still signals frames on its own schedule.

## Method

Same machine, SHA-verified *Big Buck Bunny* file, compiler settings and
paired protocol as [E11](../README.md). Each pair alternates order, four
processes per build per scenario. CPU is percent of one core. The audio
test opens the same file with video disabled. The Linux host has software
Vulkan, no physical audio device and no GPU. Audio timing here cannot
verify speaker output or hardware sync.

The backend comparisons isolate the scheduling change against b168039.
The full player comparison uses 20edbd7 to include both E11 changes.
All runs use stock GPUI, without the overlay.

## Results

| Median | CPU % | Paused CPU % | RSS MiB | Playing ms | Seek ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Unmounted video](video.jsonl), timer | 7.52 | 1.01 | 66.14 | 225.12 | 51.73 |
| Unmounted video, bus | 7.59 | 0.26 | 66.31 | 240.52 | 41.48 |
| [Audio only](audio.jsonl), timer | 1.95 | 0.83 | 54.18 | 142.89 | 10.95 |
| Audio only, bus | 1.67 | 0.20 | 54.27 | 182.28 | 3.40 |

The largest consistent improvement is idle CPU. Every paused bus
measurement was lower than every paused timer measurement in its group.
Seek medians improved, but the Playing event came later in both series.
Windowless video CPU and RSS were essentially unchanged. The small
active audio difference needs confirmation on a physical audio device.

[Full controls](full.jsonl) across both E11 changes. Median process CPU
was 37.18% before and 35.51% after, 39.88% and 38.21% including Xvfb.
RSS was 187.62 and 188.07 MiB. Presented cadence was 23.80 and 23.85 fps
with 1.5 median drops per ten seconds, six total in each build. The
30% goal remains open. The two series in E11 do not establish a
consistent visible memory reduction.

## Repeated opens

[Timer](timer-reopen.jsonl) then [bus](bus-reopen.jsonl), one process
per build, 100 cycles each. Run the same reopen example in b168039 and
in the candidate tree. Each cycle opens the same muted video without
a window, waits for Playing and at least 100 ms of media time, releases
the player, waits 100 ms and asserts the weak handle no longer upgrades.
Sampling every 20 ms limits timing precision. File counts include the
directory opened to read /proc/self/fd. This is a resource lifetime
check, not an alternating speed comparison.

Both completed all cycles. Each timer snapshot had 27 descriptors,
each notification snapshot 28. Median time to reach 100 ms on cycles
2–100 was 152 vs 151 ms. The cold startup difference did not recur at
that resolution. CPU per warm cycle was 65 vs 66 ms.

| RSS MiB, median after release | 1–20 | 21–40 | 41–60 | 61–80 | 81–100 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Timer | 77.97 | 94.21 | 105.91 | 104.28 | 103.95 |
| Bus | 85.46 | 86.74 | 96.12 | 101.32 | 108.14 |

The bus run does not establish a memory plateau. Inspect native buffer
pools, allocator retention and live allocations separately before
attributing the increase to a leak. The entity and descriptor checks
alone cannot settle that question.

## Verification

Build and run as in [E11](../README.md), also running compare.py with
`--audio`. Run the remount probe and these checks in the repository root.
The local caption fixture copies the same streams into a temporary MKV.
It adds one synthetic line with an explicit start and end time.

```sh
export GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4"
fixture=$(mktemp -d)
export GPUI_AV_CAPTION_CLIP="$fixture/subtitled.mkv"
printf '1\n00:00:00,500 --> 00:00:01,500\nOrchard\n' > "$fixture/cue.srt"
ffmpeg -i "$GPUI_AV_CLIP" -i "$fixture/cue.srt" -map 0:v -map 0:a -map 1:s -t 5 -c copy "$GPUI_AV_CAPTION_CLIP"
cargo test --locked -p gpui-av-gstreamer session::tests -- --ignored --test-threads=1
cargo test --locked -p gpui-av-gstreamer playbin_plays_through_the_proxy -- --ignored
cargo test --locked -p gpui-av-player audio_plays_and_seeks -- --ignored
cargo run --release --locked -p gpui-av-lab --example reopen -- "$GPUI_AV_CLIP" 100
```

## Attribution

The readiness design follows Wim Taymans and the GStreamer contributors'
[GstBus event loop API](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstbus.c)
(© 2004 Wim Taymans, LGPL-2.0-or-later). Implementation written independently.
The smol-rs contributors' [async-io](https://docs.rs/async-io/2.6.0/async_io/struct.Async.html#method.new_nonblocking)
and [futures-lite](https://docs.rs/futures-lite/2.6.1/futures_lite/future/fn.or.html)
supply registration and timer selection. Both manifests offer MIT or
Apache-2.0. These are existing locked dependencies, now referenced directly
by the Linux backend. No third-party code was copied.

## Follow-up on retained memory

Repeat the notification build's 100-cycle run in a new process with
`MALLOC_ARENA_MAX=2` set for that command only. glibc then limits the
number of independent memory allocation pools (arenas). See the
[glibc allocation tunables](https://sourceware.org/glibc/manual/latest/html_node/Memory-Allocation-Tunables.html).
The [diagnostic run](two-arenas.jsonl) held 28 descriptors throughout.
Its median post-release RSS in successive blocks of 20 was 73.87,
74.19, 73.96, 74.61 and 74.77 MiB, versus 108.14 MiB for the last
20 with defaults. Warm time to reach 100 ms was 151 ms in both runs.

Allocator retention is a plausible contributor to growth. This single
diagnostic cannot exclude leaks. Changing the host process allocator
can increase contention across an entire app. gpui-av leaves this
setting alone. Profile decoder worker reuse and peak live allocations
next, with the default allocator. Do not count this as a product saving.

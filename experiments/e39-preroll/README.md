# E39 — Does resuming copy the paused picture again?

## Finding

GStreamer supplies a paused picture (preroll) after an accurate seek.
Appsink documents that it will deliver that sample again on playback.
Our session already ignores timestamps equal to the current picture.
That check ran **after** the streaming thread allocated and filled
another image, notified GPUI and passed the image across threads.

A [diagnostic trace](trace.txt) on the old backend records the preroll
flag, timestamp in ns and mount count. It contains 455 callbacks. At
startup the zero timestamp appeared twice while unmounted. At each
of the 20 paused seeks the target appeared three times while mounted.
One example at four seconds follows.

```text
PICTURE true 4000000000 mounts=1
PICTURE false 4000000000 mounts=1
PICTURE false 4000000000 mounts=1
PICTURE false 4041666666 mounts=1
```

The second normal callback is an observation on this file and plugin
set. The API only promises the first replay. A repeated timestamp
does not prove the pixel buffers are byte-identical. This change
preserves the session's existing presentation policy.

## Implementation

The [GStreamer inbox](../../crates/gpui-av-gstreamer/src/pipeline.rs)
holds the last accepted ready timestamp under the same lock as the
pending frame. Taking a ready image guarantees that the session has
that picture or has already accepted the same timestamp. Taking a
deferred sample clears the marker because mapping may fail. The
marker holds no image or buffer reference. A hidden view only retires
its last picture when there is a pending replacement, which prevents
the fast path until the replacement is taken.

Check only mounted, non-preroll callbacks with a known timestamp.
Use the existing last-received timestamp as a cheap negative check.
Only a match requires locking before the copy. Skip a repeat when
no other picture is queued and the UI has already taken a ready
image at that timestamp. If two callbacks arrive before the UI takes
the first, the latest still wins. Keep the session-side check for
races and deferred samples. No change to clocking, seek commands,
appsink lateness policy, GPUI, image quality or buffering.

## Setup

Compare 13c6e84 with the change, using the same [lab example](../../lab/examples/pacing.rs)
on both sides. Debian 13, Intel Xeon Platinum 8573C, four-core quota,
16 GiB, Rust 1.100.1, GStreamer 1.26.2, stock GPUI 0.3.16, Xvfb
1280×800 at 1× and Mesa lavapipe software Vulkan. Full 800×530
player with controls, 800×450 picture, no overlay. Muted with no
sound device or hardware GPU. SHA-256 verified 640×360 H.264/AAC
MP4 of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Four pairs, ABBA twice. Each process warms up for three seconds after
first picture, plays for ten measured seconds, pauses and measures
idle CPU for two seconds. CPU is the whole player process with
100% per core. RSS sampled at the end of active playback and 500 ms
after release. Clock offset is the session maximum during active
sampling. Physical display and speaker sync remain unmeasured.

Run [E23's](../e23-seeking/) twenty paused seeks to whole seconds.
After each target picture arrives, settle for 50 ms, resume, wait
for at least three new pictures, pause and settle for 100 ms.
Count any additional pictures, including the next paused preroll.
Poll for the first new picture every 5 ms. Resume CPU is process
time from the play request through the pause settling period.
Seek latency is measured separately. No trace logging during timing.

The [runner](compare.py) parses copy and draw counts from the existing
GStreamer diagnostics at teardown. Both include startup and every
transition. Excess copies are copies minus draws. This includes any
copied frames lost before drawing. It cannot identify the exact cause
of an individual loss. Each successful copy here fills 921,600 bytes.
This measures output bytes, not total system memory traffic.

Check the active window and each short resume against sorted packet
timestamps from [E35](../e35-accounting/). Record the signed residual
(packet span minus submissions minus reported losses). The first pair
stopped the original checker on an extra reported loss during a
resume. Retained both rows, recorded signed differences separately
and continued the remaining six processes in order. A QoS buffer
report at a seek boundary need not correspond to a missing timestamp.
Do not turn this difference into extra submissions or suppress it.

## Results

[Eight processes](runs.jsonl). Medians except counts and the pooled
80 resume intervals per build. Sum counts across all four runs per
build. The copy and draw counts include startup, steady playback,
pause, seek and resume. The ten-second window appears separately.

| Metric | Before | After |
| --- | ---: | ---: |
| Full session copies | 1,820 | 1,660 |
| Full session draws | 1,654 | 1,655 |
| Copies minus draws by process | 43, 40, 42, 41 | 0, 1, 0, 4 |
| Full session reported losses | 7 | 6 |
| Active CPU % | 30.47 | 30.44 |
| Active RSS MiB | 170.09 | 170.08 |
| Active submissions / packet span | 958/960 | 956/960 |
| Active reported losses | 2 | 4 |
| Clock offset ms | 24.15 | 33.24 |
| First picture ms | 396.21 | 576.63 |
| Paused CPU % | 0.48 | 0.45 |
| Paused seek p95 ms | 59.78 | 58.64 |
| RSS after release MiB | 166.14 | 165.88 |
| Resume submissions / packet span | 320/322 | 320/320 |
| Resume reported losses | 2 | 1 |
| First newer picture median ms | 61.05 | 61.13 |
| First newer picture p95 ms | 67.90 | 63.75 |
| CPU per resume mean ms | 71.13 | 72.74 |
| CPU per resume p95 ms | 96.27 | 104.89 |

All active windows balanced exactly. All 160 seek targets matched.
Of 160 resumes, 159 balanced. In the first candidate process one
resume from one second submitted four pictures through 1.166666666 s
and reported one loss, residual −1. Each build reported one further
loss outside the active and resume intervals. The partial windows
exclude startup, initial pause and transitions. Keep the anomaly open.

**Decision.** Skip the previously redundant copy on the existing
GStreamer path. Across 80 resumes per build, the candidate made 160
fewer copies in total while drawing one more picture. That is 140.625
MiB less destination data written across four sessions, not an RSS
saving. The comparison of copies minus draws improved in all four
pairs. The new branch cannot skip an advancing timestamp. The real
session test checks that the first queued picture on resume advances
after unmounting and returning.

No demonstrated improvement in whole-player CPU or RSS. The candidate
had higher mean resume CPU, slower startup, higher clock offset and
two more active losses, all four candidate active losses in one
process. The copy count is the repeatable result. Keep the existing
architecture and performance gates. Test longer clips, other plugins
and repeated timestamp discontinuities before extending the filter.

## Reproduce

Use a dedicated Linux X display, a writable shader cache, ffprobe,
Python 3 and the system GStreamer plugins. Run at this revision.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
d=experiments/e39-preroll
root=$(mktemp -d)
mkdir "$root/old"
git archive 13c6e84 | tar -xC "$root/old"
cp lab/examples/pacing.rs "$root/old/lab/examples/"
cargo build --release --locked --manifest-path "$root/old/Cargo.toml" \
    --target-dir "$root/a" -p gpui-av-lab --example pacing
cargo build --release --locked --target-dir "$root/b" -p gpui-av-lab --example pacing
python3 -m unittest discover -s "$d"
python3 "$d/compare.py" "$root/a/release/examples/pacing" \
    "$root/b/release/examples/pacing" > "$root/runs.jsonl"
python3 "$d/summary.py" "$root/runs.jsonl"
export GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4"
cargo test --locked -p gpui-av-gstreamer hidden_picture_lifetime -- --ignored
cargo test --locked -p gpui-av-gstreamer --all-features hidden_picture_lifetime -- --ignored
```

For the diagnostic only, after the comparison, apply the log patch to
the disposable baseline. The archived trace omits buffer addresses.
The patch records only the fields used for analysis.

```sh
patch -d "$root/old" -p1 < "$d/trace.patch"
cargo build --release --locked --manifest-path "$root/old/Cargo.toml" \
    --target-dir "$root/a" -p gpui-av-lab --example pacing
"$root/a/release/examples/pacing" "clips/real/Big Buck Bunny.mp4" --resume 2>"$root/log"
grep '^PICTURE ' "$root/log"
```

## Credit

GStreamer 1.26.2 [appsink preroll contract](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/app/gstappsink.c#L1782-L1805)
and [callback implementation](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/app/gstappsink.c#L1016-L1035),
© 2007 David Schleef, 2008 Wim Taymans. Verified LGPL-2.0-or-later in
the source header. The early check is an independent implementation
of gpui-av's existing duplicate policy. No GStreamer code or plugins
copied.

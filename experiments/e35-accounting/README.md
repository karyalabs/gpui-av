# E35 — Where did the missing frames go?

[E34](../e34-hidden/) recorded 218 pictures and three drops in ten
seconds. Can the pipeline lose pictures before they reach our sink?

Yes. On the original backend, stopping the test process for 800 ms
produced [214 submissions and three reported drops](trace.json).
The [bus trace](trace.txt) includes one late sink buffer, three
videoflip drops and 20 decoder drops. The sink loss is already included
in the three. The other 23 account for the gap to 240. This reproduces
the symptom. We have no bus trace from the original E34 incident.

## Change and limits

Use GStreamer's cumulative buffer counts separately for decoder,
videoflip, videoconvert and our sink. Count increments only, reset
the previous readings on a successful flushing seek and keep session
totals. Require a single known video stream for upstream attribution.
Ignore audio, unknown counts, unrelated elements and non-buffer units.
No probes installed on the frame path. No changes to rendering,
lateness thresholds, buffering or decoder choice.

This is still a lower-coverage metric than a display trace. Some
decoders discard pictures silently. Multiple instances of the same
stage, plugin-specific resets and messages queued across flushes can
skew counts. Multivideo inputs still have only sink and application
coverage. The public count measures reported losses, not scanout.

## Method

Compare 0d35ac4 with this change on Debian 13, Xeon Platinum 8573C,
four-core quota, 16 GiB, Xvfb 1280×800 at 1×, software Vulkan via
Mesa lavapipe, Rust 1.100.1, GStreamer 1.26.2 and stock GPUI 0.3.16.
No GPU, overlay or sound card. Both builds run the same muted
[full player](../../lab/examples/pacing.rs) with live controls, an
800×450 picture and an 800×530 window. Same SHA-256 checked 640×360
H.264/AAC MP4 of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Two normal pairs in ABBA order, two stalled pairs in ABBA order,
then two more normal pairs in BAAB order to check the initial CPU
and RSS increase. Fresh process, first picture,
three seconds of warmup, ten seconds measured, pause, twenty seeks
and release. In the stress group only, suspend the child at seven
seconds after launch for 800 ms. The media clock keeps advancing.
Compare CPU only within a condition. Suspension reduces available
work time. All CPU figures count player process threads, 100% per core.
RSS is sampled at the end of active measurement.

For this fixture there is one video packet per picture. Match the
latest submitted timestamps at the two sample boundaries to
sorted ffprobe packet PTS within 1 µs. Subtract their indices to find
the number due after the starting picture through the ending picture.
Subtract submissions and reported drops from this span. Positive
residual means unexplained gaps, negative means excess counts.
Allow ±1 in the check because bus and presentation snapshots can
straddle a frame. Also check the elapsed media time and span so a
frozen player cannot pass. Never add inferred gaps to runtime stats.
This checks accounting only. Even a residual of zero can include drops.

## Results

[All 12 runs](runs.jsonl). Medians per group except summed frame
counts. Clock offset is the median of the session maxima.

| Metric | Normal before | Normal after | Stall before | Stall after |
| --- | ---: | ---: | ---: | ---: |
| Packet span | 960 | 960 | 479 | 480 |
| Submitted | 949 | 956 | 430 | 432 |
| Reported drops | 11 | 4 | 3 | 48 |
| Unexplained | 0 | 0 | 46 | 0 |
| CPU % | 34.74 | 38.62 | 31.78 | 30.76 |
| RSS MiB | 170.45 | 171.17 | 169.93 | 170.06 |
| Clock offset ms | 46.99 | 55.81 | 807.75 | 806.44 |
| First picture ms | 438.49 | 520.96 | 462.17 | 397.12 |
| Paused CPU % | 0.48 | 0.81 | 0.47 | 2.03 |
| Paused seek p95 ms | 64.90 | 92.33 | 61.62 | 61.92 |
| RSS after release MiB | 165.95 | 166.35 | 165.08 | 165.87 |

Both stalled baseline runs missed 23 losses each. Every other run
balanced exactly. All 240 paused seeks reached the requested timestamp.
Adopt the reporting fix. The normal runs had higher CPU, memory and
seek latency with the change. This small series cannot isolate their
cause. No performance win or frame parity claim. Retest throughput
on a dedicated host before drawing conclusions about overhead. Keep
the under-30% goal open and use the timestamp audit on future trials.

## Reproduce

Use a dedicated Linux display as above with the system GStreamer
plugins, Python 3 and ffprobe. Run from this experiment's commit.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
root=$(mktemp -d)
mkdir "$root/old"
git archive 0d35ac4 | tar -xC "$root/old"
cp lab/examples/pacing.rs "$root/old/lab/examples/"
cargo build --locked --release --manifest-path "$root/old/Cargo.toml" \
    --target-dir "$root/before" -p gpui-av-lab --example pacing
cargo build --locked --release --target-dir "$root/after" -p gpui-av-lab --example pacing
d=experiments/e35-accounting
python3 -m unittest discover -s "$d"
python3 "$d/compare.py" "$root/before/release/examples/pacing" \
    "$root/after/release/examples/pacing" > "$root/runs.jsonl"
python3 "$d/summary.py" "$root/runs.jsonl"
```

For the diagnostic only, apply [trace.patch](trace.patch) to a clean
0d35ac4 and rebuild the original example. Run the following from the
project root with the diagnostic binary. The trace build predates the
timestamp fields. Keep logging disabled in the comparison.

```sh
PYTHONPATH=experiments/e35-accounting python3 -c \
    'import compare, sys; print(compare.run(sys.argv[1], True))' \
    "$root/before/release/examples/pacing" 2>"$root/log"
grep '^QOS ' "$root/log"
```

## Credit

GStreamer 1.26.2 defines the counter semantics. Verified LGPL-2.0-or-later
in the following source headers. We consume public messages and wrote
the collector independently. No code or plugins copied.

- [Video decoder](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/video/gstvideodecoder.c#L3197-L3256)
  © 2008 David Schleef, 2011 Mark Nauwelaerts and Nokia Corporation
  (contact Stefan Kost), 2012 Collabora Ltd. (Edward Hervey).
- [Base transform](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/libs/gst/base/gstbasetransform.c#L2074-L2125)
  © 1999–2000 Erik Walthinsen, 2005 and 2008 Wim Taymans,
  2005 Andy Wingo and Thomas Vander Stichele.
- [Base sink](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/libs/gst/base/gstbasesink.c#L4056-L4070)
  © 2005–2007 Wim Taymans.

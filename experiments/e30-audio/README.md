# E30 — Which audio samples actually reach the sink?

## Question

[E27](../e27-tracks/) checked the reported audio track. [E29](../e29-preroll/)
found intermittent GStreamer format errors when switching between
22.05 kHz stereo and 44.1 kHz mono AAC. Does selecting a track change
the decoded sound before the next loop? Does it survive a loop?

## Why measure the signal

At `e339cf4` the selected index could change while the previous sound
continued for over a second. In one capture the requested 640 Hz
opening tone never reached the sink before a switch back to 320 Hz
one second later. This happened even without diagnostic messages.

GStreamer's [playbin audio selection](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c#L2018-L2068)
brackets selector changes with custom events. [Playsink](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaysink.c#L2172-L2295)
can flush its audio queue on the next buffer. A second manual seek
after that path previously produced format errors. The following tests
do not identify the precise internal race.

## Alternatives

- Keep the original `current-audio` setter as the reference.
- Pause, use that setter, flush at the same position and resume.
  One trial logged 90 critical diagnostics, including buffer size
  and audio metadata errors. Another timed out after delivering
  only 1.02 seconds of sound. Reject this approach.
- Pause, select the public [input-selector active pad](https://gstreamer.freedesktop.org/documentation/coreelements/input-selector.html#input-selector:active-pad),
  flush and resume. One trial still timed out with 1.02 seconds.
- [Select the pad before seeking](direct.jsonl) without pausing.
  All 64 candidate windows passed. A separate muted automatic-output
  session logged 111 critical diagnostics, so reject it.
- [Hold the selector output](guarded.jsonl) while selecting and seeking.
  The audio-only runs still had 96 critical diagnostics and one wrong
  window, with one video drop in the video runs. Reject it.

## Experiment with flush order

The selector [marks events pending](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/plugins/elements/gstinputselector.c#L1509)
when selecting a new pad. A [flush stop](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/plugins/elements/gstinputselector.c#L584)
can [reset that flag](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/plugins/elements/gstinputselector.c#L339-L352)
before the new format reaches the sink. Test the reverse order.
Hold data on both selector inputs, allow flush events, issue a
synchronized local seek at the current clock position, then activate
the new input before releasing both probes. The selector signals
playbin, which updates its reported index. Keep the normal property
setter for network media, unknown position, pending or active seeks,
failed seeks, ended sessions and unrecognized combiners. There are
no probes during steady playback.

This path uses the documented [get-audio-pad action](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c#L1269-L1286)
and checks that the parent is a GstInputSelector. It does not rely on
element names, queue limits, fixed delays or a replacement decoder.
A seek may cause a visible delay and extra video decode work. A local
nonseekable file can still have queued audio.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, GStreamer
1.26.2, Rust 1.100.1, gpui-pre 0.3.16. No GPU or sound card. Use
[one file](fixture.sh) in both builds. Copy the first three seconds
of H.264 from the SHA-256 checked 640×360 *Big Buck Bunny* sample,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Replace the soundtrack with two generated sine waves in AAC.
Track zero is 320 Hz at 22.05 kHz stereo. Track one is 640 Hz at
44.1 kHz mono.

Only the Linux unit test build can replace the final audio output
with a clocked [fdsink](https://gstreamer.freedesktop.org/documentation/coreelements/fdsink.html)
writing to a temporary file descriptor. The capture branch converts
both streams to mono 44.1 kHz S16LE so a single checker can read them.
The production library has no capture hook or forced sample format.
Use a fresh process per trial. Choose either track before loading,
switch immediately after Playing or after one second, loop once,
disable looping and require Ended. Test audio-only and unmounted video.
Each of the eight scenarios runs in AB, BA order.

The [checker](check.py) measures four 200 ms windows starting 0.4,
1.6, 2.4 and 4.4 seconds into the emitted samples. It projects each
window onto the sine and cosine at each input frequency. Require a
signal above 100 RMS sample units and at least 80% of its power at
the expected frequency. Silence, short output and a wrong tone fail.
The last window checks the second pass. The times are offsets into
PCM data. They do not measure wall-clock switch latency, clicks,
gapless playback, physical speaker output or lip sync.

## [Results](runs.jsonl)

A is the previous backend. B holds both inputs and switches after the local seek.
Each column covers eight processes. CPU is the median for the entire
debug test process including startup, looping, teardown and the test
executor, with 100% equal to one core. Peak RSS uses Linux child
resource usage. Counts are totals and timings are medians.

| Metric | Audio A | Audio B | With video A | With video B |
| --- | ---: | ---: | ---: | ---: |
| All four tones correct | 2/8 | 8/8 | 2/8 | 8/8 |
| Correct 200 ms windows | 25/32 | 32/32 | 26/32 | 32/32 |
| Critical diagnostics | 2 | 0 | 0 | 0 |
| Process CPU % | 6.05 | 6.06 | 10.83 | 10.12 |
| Peak RSS MiB | 51.88 | 52.25 | 74.33 | 73.47 |
| Captured PCM seconds | 6.15 | 6.13 | 6.14 | 6.13 |
| Process seconds | 6.37 | 6.31 | 6.34 | 6.33 |
| Unmounted replacements | 0 | 0 | 1144 | 1156 |
| Reported video drops | 0 | 0 | 0 | 0 |

All 32 runs reported the expected track indices. Only four baseline
runs delivered the expected tone in all four windows. Every candidate
run passed. Neither mode submitted pictures to a window. The video
branch decoded through seeks, so replacement counts can differ.
Keep this for track correctness. Audio-only CPU and peak memory rose
slightly. These tests do not measure full-player performance. Zero
diagnostics in 16 trials cannot exclude an intermittent failure.
The [muted automatic-output check](automatic.jsonl) also runs the E27
loop case three times and switches between both tones three times per
direction. All nine processes finished without critical diagnostics.
ALSA reported no sound card. Test real speakers, network sources, seeks
concurrent with changes, and other GStreamer versions separately.

## Reproduce

Run on Linux with FFmpeg, GStreamer including AAC and Matroska support,
the workspace dependencies and Python 3. No captured audio is committed.

```sh
set -eu
export CARGO_PROFILE_DEV_DEBUG=0
scripts/fetch-real-clips.sh --sample
d=experiments/e30-audio
clip=$(sh "$d/fixture.sh")
root=$(sh "$d/build.sh")
python3 "$d/check.py" "$clip" "$root/before" "$root/after" > "$root/runs.jsonl"
python3 "$d/report.py" < "$root/runs.jsonl"
tracks=$(sh experiments/e27-tracks/fixture.sh)
python3 "$d/automatic.py" "$root/after" "$tracks" "$clip" > "$root/automatic.jsonl"
```

## Attribution

GStreamer 1.26.2 [playbin](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c)
© 2007 Wim Taymans, 2011 Sebastian Dröge and 2013 Collabora Ltd.,
and [playsink](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaysink.c)
© 2007 Wim Taymans and 2011 Sebastian Dröge, both LGPL-2.0-or-later
per their source headers. Credit for [input-selector](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/plugins/elements/gstinputselector.c)
goes to Julien Moutte, Jan Schmidt, Ronald S. Bultje, Andy Wingo,
Wim Taymans, Nokia Corporation, Sebastian Dröge and contributors.
Debian's installed `libgstreamer1.0-0` copyright inventory lists the
selector under LGPL-2.0-or-later. The [pad probe API](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstpad.h#L512-L530)
credits Erik Walthinsen (1999–2000) and Wim Taymans (2000), also
LGPL-2.0-or-later per the header. This experiment uses the same
selector mechanism as playbin and independently coordinates a local
seek. No upstream code, media or codecs bundled.

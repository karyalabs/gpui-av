# E29 — Does a paused picture have the right subtitle?

## Question

[E28](../e28-captions/) verified picture timestamps after seeking and
caption timing during playback. Does the embedded text match the same
sidecar track when the user seeks without resuming?

## Competing approaches

- At `ad4410a`, the first paused seek discarded the subtitle history.
  A normal appsink sample becomes available during playback. Waiting
  for that queue while paused left the caption blank.
- [Preroll alone](preroll-only.jsonl) used the text sink's separate
  zero-timeout preroll read. In a single 20-seek diagnostic, four
  of 18 in-cue seeks showed text. A seek can start decoding inside a
  subtitle interval after its packet. The demuxer did not always
  provide that cue again.
- Keep the preroll read and retain finite, timed cues across local
  seeks in the existing eight-entry history. Preserve a known longer
  interval when a clipped copy arrives with the same end and text.
  Prefer the latest applicable start when earlier text arrives after a
  backward seek. Clear history on language changes and network seeks.
  Never seek earlier to recover text or start a second decoder.

This is bounded recovery. A long cue that has never been read or was
evicted can still be missing if the demuxer does not preroll it.
Streaming seeks, other containers and platform backends need their own
checks. Retained subtitle bytes vary with the text, just as during
playback. The history bound counts samples, not bytes.

## Setup

Same [E28 fixture](../e28-captions/fixture.sh) and protocol for both
builds. Copy H.264 and AAC from the verified 640×360 *Big Buck Bunny*
excerpt, © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/),
into a local Matroska file with two synthetic timed subtitle lines.
Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1× with Mesa lavapipe software Vulkan. Rust 1.100.1, stock gpui-pre
0.3.16, GStreamer 1.26.2. Full 800×530 controls, no overlay, muted
without a physical sound card, GPU device or HDR panel.

Run four alternating AB, BA, AB, BA pairs. After observing the first
submission, warm up three seconds, measure ten seconds, pause, settle
250 ms and measure two seconds idle. Issue 20 paused seeks per process.
Sample the embedded text 50 ms after seek completion and picture
submission. Each run targets “Orchard” ten times, “Forest” eight times
and the gap twice. Verify actual submitted timestamps separately.
Release the player, retain the window and check the weak handle after
500 ms. CPU 100% is one core. RSS is resident memory at the indicated
point. Clock offset and submissions cannot establish physical sync.

## [Results](results.jsonl)

Values are medians per build except for counts summed over all four
runs and the maximum seek timestamp error.

| Metric | Before | After |
| --- | ---: | ---: |
| Correct captions on in-cue seeks | 0/72 | 72/72 |
| Correct blank gaps | 8/8 | 8/8 |
| Seek picture submissions | 80 | 80 |
| Dropped during seeks | 0 | 0 |
| Maximum seek picture error ms | 0 | 0 |
| Seek p95 ms | 54.36 | 58.94 |
| First picture ms | 618.36 | 430.54 |
| Playing CPU % | 34.97 | 36.22 |
| Idle CPU % | 0.58 | 0.56 |
| Playing RSS MiB | 186.89 | 186.85 |
| RSS after release MiB | 175.17 | 175.21 |
| Worst clock offset ms | 33.41 | 29.99 |
| Submitted fps | 23.95 | 23.85 |
| Playback submissions | 955 | 956 |
| Playback drops | 5 | 5 |

Keep this for correctness. Median playing CPU and seek p95 rose.
RSS barely moved. Both builds missed the 30% CPU and zero-drop goals.
Do not compare with the unmodified MP4 or infer a startup improvement
from this short series.

## Pixel check

Use a separate held run on a dedicated test display. At 4, 12 and 7
seconds hash the upper 800×450 RGB pixels of the same paused window
with embedded text, the original SubRip sidecar, then an empty sidecar.
Exclude the controls whose subtitle state can change. A nonempty line
must differ from the empty track. The gap must match it. Only hashes
are stored. Compare the [before](before-pixels.jsonl) and
[after](after-pixels.jsonl) captures. Before, all three embedded
hashes matched the empty track. After, all three matched the sidecar,
and the two in-cue hashes differed from the empty track.

## Reproduce

Run from the E29 checkout on Linux with the E28 dependencies, Python 3,
ImageMagick and xwininfo. Use a dedicated 1× X server. Both builds use
the same lab code.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
clip=$(sh experiments/e28-captions/fixture.sh)
d=experiments/e29-preroll
root=$(mktemp -d)
mkdir "$root/src"
git archive HEAD | tar -x -C "$root/src"
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
for build in before after; do
    rev=ad4410a
    if [ "$build" = after ]; then rev=HEAD; fi
    for file in ffi pipeline session; do
        path=crates/gpui-av-gstreamer/src/$file.rs
        git show "$rev:$path" > "$root/src/$path"
    done
    (cd "$root/src" && cargo build --release --locked --target-dir "$root/target" -p gpui-av-lab --example pacing)
    cp "$root/target/release/examples/pacing" "$root/$build"
done
python3 "$d/compare.py" "$clip" "$root/before" "$root/after" > "$root/results.jsonl"
python3 "$d/report.py" < "$root/results.jsonl"
python3 "$d/pixels.py" "$root/before" "$clip"
python3 "$d/pixels.py" "$root/after" "$clip" --check
```

## Regression checks and open audio issue

The E11 single-cue file also passed a cold pause test without ever
starting playback. Seek to 1 s, 3 s and 750 ms. Require “Orchard”,
a gap and “Orchard” when each seek completes.

All seven session assertions passed with default and optional features.
The all-features run logged 128 GStreamer audio critical diagnostics
during E27's mixed-rate switch and loop test. The stricter diagnostic
check failed. Run the following with E11's `GPUI_AV_CAPTION_CLIP` and
E27's `GPUI_AV_TRACK_CLIP` set.

```sh
cargo test --locked -p gpui-av-gstreamer paused_caption_prerolls -- --ignored
cargo test --locked -p gpui-av-gstreamer --all-features alternate_tracks_survive_a_loop -- --ignored --nocapture
```

Repeated the second command's test executable in AB, BA, AB order.
Counts of “GstAudioInfo argument is not equal to the GstAudioMeta's
attached info” were 0, 0, 0, 148, 0, 0. The fourth run was the original
`ad4410a` build. The diagnostics followed the video session during
audio-only playback. Both versions can encounter this issue. Neither
the track index assertions nor muted playback can verify sound quality.
Keep mixed-rate audio transitions open independently of the text fix.

## Credit

David Schleef (© 2007), Wim Taymans (© 2008) and GStreamer contributors
implemented [appsink and its separate preroll queue](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/app/gstappsink.c).
The Debian `gstreamer1.0-plugins-base` copyright inventory lists this file
under LGPL-2.0-or-later. The backend calls the public
[try_pull_preroll API](https://gstreamer.freedesktop.org/documentation/applib/gstappsink.html#gst_app_sink_try_pull_preroll).
Pixel checks adapt this project's [E25 window verification](../e25-atlas/check.py).
No external source, codecs or media bundled.

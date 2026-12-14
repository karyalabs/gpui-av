# E27 — Subtitle changes, alternate audio and looping

## Question

Does GStreamer deliver the selected language when a short attachment
is already buffered? Do track choices survive a loop and can playback
still end when looping is disabled?

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, GStreamer
1.26.2, Rust 1.100.1. Generate a new local Matroska fixture from the
first four seconds of the same SHA-256 checked *Big Buck Bunny* excerpt,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Keep the original video and audio bitstreams, add a generated 640 Hz
tone as the second AAC stream and two synthetic timed text streams.
The language tags distinguish choices. They do not describe the tone.
The test checks audio selection metadata and the playback clock with
muted output. There is no physical audio device on this machine.

The [tests](../../crates/gpui-av-gstreamer/src/session.rs) request
French before preroll, then in a fresh session request a nonexistent
track before loading. Switch from English to French while the first
caption is active. Require the old cue to disappear immediately and
the new text to arrive. Check the alternate audio index, switch back,
wait for the end and a wrap to the first second, and require French
again. Disable captions and looping, then require Ended. Repeat the
loop and audio checks with video disabled.

## Results and design choice

- At `ad00987`, selecting nonexistent track 99 enabled text track 0.
  Bypassing that first failure, switching languages left “Orchard”
  visible. Reject unavailable tracks before changing display state.
- Clearing the cached cue alone removed “Orchard”, but the next text
  received was “Tree” from the old stream. Reset the buffered data on
  an actual local subtitle change with a flushing seek at the current
  position. Skip this for streams, ended sessions and pending or active
  user seeks. The internal refresh emits no user seek request.
- Also flushing on audio changes produced 316 GStreamer audio metadata
  diagnostics in one run with the 22.05 kHz stereo and 44.1 kHz mono
  tracks. Leave audio changes to playbin. The check fails on any
  GStreamer critical diagnostic.
- After looping, both “Verger” and “Arbre” arrived before the clock
  reached the first cue. A single latest value lost “Verger”. Keep
  up to eight recent cues, matching the text appsink limit. Look up
  the latest started cue and check its end. Clear history on successful
  seeks and language changes. Share caption text across reads.

This covers short local files. Streaming language changes, a change
during a user seek, more than eight future cues, audible output,
physical sync and other platforms remain open. A flush can cost extra
decode work. No claim of gapless playback or improved steady CPU.

### [Linux runs](linux.jsonl)

Four fresh test processes in default, all features, all features,
default order. Both tests passed each time without critical diagnostics.
CPU includes setup, the test executor and teardown in a debug test build.
100% is one core. Peak RSS comes from Linux child resource usage.

| Backend build | Process CPU % | Peak RSS MiB | Loop session drops |
| --- | ---: | ---: | ---: |
| Default | 9.30, 7.51 | 83.71, 83.55 | 0, 0 |
| All features | 8.35, 7.16 | 87.27, 86.20 | 0, 0 |

Each video loop test counted 192 unmounted replacements, each audio-only
session zero. There was no window and zero submitted pictures. These
numbers describe functional test cost. Use E13 and E26 for playback
comparisons. The original backend failed before completing this workload.

## Reproduce

Use a Linux machine with FFmpeg, Python 3 and the GStreamer plugins
for Matroska, H.264, AAC and SubRip. From the repository root run

```sh
set -eu
scripts/fetch-real-clips.sh --sample
d=experiments/e27-tracks
GPUI_AV_TRACK_CLIP=$(sh "$d/fixture.sh")
export GPUI_AV_TRACK_CLIP CARGO_PROFILE_DEV_DEBUG=0
build_tests() {
    cargo test --locked -p gpui-av-gstreamer --no-run --message-format=json "$@" |
        python3 -c 'import json,sys
print(next(x["executable"] for x in map(json.loads,sys.stdin) if x.get("executable") and x["target"]["name"]=="gpui_av_gstreamer"))'
}
default=$(build_tests)
all=$(build_tests --all-features)
python3 "$d/check.py" "$default" default
python3 "$d/check.py" "$all" all
python3 "$d/check.py" "$all" all
python3 "$d/check.py" "$default" default
```

## Attribution

Credit to [playbin](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c)
© 2007 Wim Taymans and 2011 Sebastian Dröge and
[appsink](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.26.2/subprojects/gst-plugins-base/gst-libs/gst/app/gstappsink.c)
© 2007 David Schleef and 2008 Wim Taymans, and GStreamer contributors.
Both files are LGPL-2.0-or-later according to Debian's installed
`gstreamer1.0-plugins-base` copyright inventory. This uses the public
track properties, sample timestamps and flushing seek API. FFmpeg is
an external fixture tool. No upstream source, codec or media bundled.

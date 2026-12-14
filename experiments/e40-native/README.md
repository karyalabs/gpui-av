# E40 — Can we collect native playback evidence on hosted desktops?

Test AVFoundation on macOS and Media Foundation on Windows against mpv
without losing the audio measurements when the display is unavailable.
The four independent attempts use [E13](../e13-reference/) route checks.
For GPUI video, build the matching lab version. Its `--probe-lifecycle`
mode flushes metrics after active playback, verified pause and all 20
seeks. Only a final row after teardown and a clean process exit can
complete the attempt. A failed row can retain partial metrics under
`checkpoint`. Never include such rows in full lifecycle comparisons.
On a paused seek timeout, check whether the event arrived, whether
the clock moved and whether any new picture was submitted. On Windows
a separate trace run follows a timeout to exclude logging from timings.
The ordinary `--lifecycle` command keeps its single JSON result.
A failed attempt has an error field and makes the command fail. Keep the
other rows for diagnosis. Run E13's four pairs on physical devices for
a comparison. A single pass cannot establish a performance advantage.

## Run

Use Python 3.12 with psutil, Bash, mpv and the workspace toolchain.
Pass the actual player executable with `--mpv` when a launcher would
hide CPU or memory costs. Run from the repository root.

```sh
bash scripts/fetch-real-clips.sh --sample
cargo build --locked --release -p gpui-av-lab --example backend --example pacing
python -m unittest discover experiments/e40-native
python experiments/e40-native/probe.py
```

The hosted workflow collects diagnostic data. It marks exit code 3
(incomplete attempts) with a warning and stores the raw records. A green
collection job alone does not establish playback. Inspect every row.
macOS requests mpv gpu after gpu-next closed IPC on a virtual display.

The hosted probe uses `--ao null` for mpv. GPUI requests muted native
output. A successful clock does not prove sound delivery. Check physical
pixel size, display scaling, actual decoder, GPU and sound route before
using the numbers. No invisible-video comparison here because a native
session can stop providing pictures when no view is attached.

## Linux smoke run

E13 Debian 13 host, Xeon Platinum 8573C, four-core quota, 16 GiB,
Xvfb at 1×, lavapipe, stock GPUI 0.3.16, GStreamer 1.26.2 fallback
audio, release opt-level 2 and 64 codegen units. Use
`--ao null --vo x11 --hwdec no` for mpv 0.40.0. Three seconds to warm
up, ten seconds of playback, process CPU relative to one core and
resident memory at the end. No physical GPU, HDR display or sound card.

| Mode | Player | CPU | RSS MiB | Pictures and losses |
| --- | --- | ---: | ---: | --- |
| Audio | mpv | 1.40% | 46.20 | disabled |
| Audio | gpui-av | 1.27% | 52.98 | zero presented |
| Video | mpv | 17.30% | 80.04 | zero renderer or decoder drops |
| Video | gpui-av | 30.37% | 170.03 | 240 submitted, zero reported drops |

[Raw records](linux.jsonl) include startup, pause, seek and release
where available. See [E13 measurement boundaries and credits](../e13-reference/#attribution-and-verification)
for the mpv contributors' JSON IPC, external GPL player and BSD-3-Clause
psutil. No code or binaries from those projects are distributed here.
Same verified [Big Buck Bunny](https://www.bigbuckbunny.org/) excerpt
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

## Hosted results

The [first workflow run](https://github.com/karyalabs/gpui-av/actions/runs/49213672014)
used 9fc3324. It completed the [macOS attempts](macos-first.jsonl)
and stopped before measuring on Windows because the executable was
installed under mpvio.install. The [second run](https://github.com/karyalabs/gpui-av/actions/runs/49214621150)
used 6af95aa. Both [macOS](macos.jsonl) and [Windows](windows.jsonl)
recorded partial results. The collection jobs passed with warnings.
No valid paired video result on either virtual desktop.

| Hosted audio | Player | CPU | RSS MiB | Paused CPU | Seek ms |
| --- | --- | ---: | ---: | ---: | ---: |
| macOS arm64 first | mpv 0.42 | 1.30% | 132.30 | 0.91% | 89.26 |
| macOS arm64 first | AVFoundation | 1.39% | 43.19 | 0.75% | 1.65 |
| macOS arm64 second | mpv 0.42 | 1.89% | 123.58 | 1.57% | 15.76 |
| macOS arm64 second | AVFoundation | 1.49% | 43.42 | 0.86% | 1.84 |
| Windows AMD64 | mpv 0.41 | 2.19% | 63.87 | 0% | 15.00 |

No picture submissions in either AVFoundation audio run. mpv disabled
video. Null vs muted device output and different seek event boundaries
prevent claims about audio efficiency or response at the speaker.

On macOS, mpv closed IPC on gpu-next and gpu. The AVFoundation surface
submitted 162 pictures with 86 losses and then 574 with 16 losses.
The ten-second timer returned after 11.60 and 24.59 seconds. Media time
tracked elapsed time in both cases despite the probe's generic clock
error. Investigate scheduling delays. Do not count either as a CPU win.

The [Windows job log](https://github.com/karyalabs/gpui-av/actions/runs/49214621150/job/151402042392)
shows Media Foundation error 0xc00d36fa creating the audio sink and no
GStreamer fallback installed. The visible lab submitted 313 pictures
since opening, then timed out seeking to four seconds while paused. No
seek event arrived. The lab assertions aborted both processes. No
usable GPUI metrics. mpv gpu-next reported software decode, 327.34%
process CPU, 126.16 MiB RSS and 94 renderer drops in ten seconds.
Reject this as a smooth playback baseline. Retest audio with an output
device, isolate seek completion and preserve active measurements if a
later phase fails. No hardware or HDR verification here.

## Windows paused seeks

The [checkpoint run](https://github.com/karyalabs/gpui-av/actions/runs/49216096341)
used 871e4d5. [Windows](windows-before-ticks.jsonl) submitted 240
pictures in 10.005 seconds at 52.47% CPU and 84.40 MiB working set.
The backend did not count skipped frames. The first paused seek moved
the clock to four seconds but produced no picture or completion event
within three seconds. The separate trace showed event 16 (seeking)
and 18 (time update) without 17 (seeked). mpv used software decode,
347.50% CPU and 127.68 MiB with 42 renderer drops. Audio sink creation
still failed in Media Foundation. [macOS](macos-checkpoints.jsonl)
delivered 270 pictures over 11.23 seconds and failed the time check.

Test a bounded wakeup for mounted views like the existing gpui-av
[AVFoundation session](../../crates/gpui-av-avfoundation/src/macos/session.rs).
Check for a new frame while paused for at most one second following
a seek. Preserve the normal engine completion event. Record timestamps
from Microsoft's [OnVideoStreamTick](https://learn.microsoft.com/en-us/windows/win32/api/mfmediaengine/nf-mfmediaengine-imfmediaengine-onvideostreamtick)
only on successful frame copies, in 100 ns units. Uses existing
Microsoft windows-rs bindings under the MIT or Apache-2.0 license.
No external source or media copied. Hosted runners can change between
jobs. Use these runs for functional checks, not speed comparisons.

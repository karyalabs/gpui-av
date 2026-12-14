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

### Bounded tick results

The [candidate run](https://github.com/karyalabs/gpui-av/actions/runs/49217174265)
used 2fe2261. [Windows](windows-ticks.jsonl) completed 20/20 paused
seeks with 20 new pictures and **zero timestamp error** for every
target. First seek 64.54 ms, p95 76.74 ms. Previously the first seek
timed out. The same verified 640×360 excerpt and 800×530 controls ran
for 10.009 s, spanning timestamps 3 to 13 s with 240 submissions.
No independent Windows drop counter or sync measurement. CPU was
76.18% and working set 85.36 MiB. First picture took 2,566 ms, paused
CPU was 0.78% and working set after release 80.78 MiB. A single
hosted VM is insufficient for a performance claim. mpv gpu-next
used software decode, 349.84% CPU and 126.32 MiB with 78 renderer
drops. It missed source cadence. The audio-only failure 0xc00d36fa
persisted. [macOS](macos-repeat.jsonl) exceeded the time window again
and mpv closed IPC. No comparable video result there.

To repeat the Windows seek check on the same file, run the probe on
Windows, redirect stdout to a fresh JSONL file, then run this check
from the project root with its path. It reads only the GPUI video
attempt. Inspect audio and mpv errors independently.

```sh
python - experiments/e40-native/windows-ticks.jsonl <<'PY'
import json, sys
rows = [r for r in map(json.loads, open(sys.argv[1], encoding="utf-8"))
        if r["mode"] == "video" and r["player"] == "gpui"]
assert len(rows) == 1 and rows[0]["system"] == "Windows"
assert rows[0]["sample"] == "543a4ad9fef4c9e0004ec9482cb7225c2574b0f889291e8270b1c4d61dbc1ab8"
assert "error" not in rows[0] and "checkpoint" not in rows[0]
m = rows[0]["metrics"]
assert m["backend"] == "mediafoundation" and m["presenter"] == "image"
assert len(m["seek_samples_ms"]) == 20 and max(m["seek_samples_ms"]) < 3000
assert m["seek_presented"] == 20 and m["seek_picture_error_ms"] == [0] * 20
print("All 20 paused seeks delivered exact pictures")
PY
```

The [Windows coverage job](https://github.com/karyalabs/gpui-av/actions/runs/49217174242/job/151410201705)
passed its backend tests. Its three optional coverage steps returned
errors. Their failure lists match the [previous Windows run](https://github.com/karyalabs/gpui-av/actions/runs/49152420696/job/151202125317).
Media Foundation could not open HEVC, VP9 or AV1 cases, including
HDR10 and HLG, and could not create the audio sink for standalone
AAC and Opus. The fallback run timed out on VP9/Opus WebM.
A green job does not certify these formats.

## Windows playback output

A media engine source error can carry a more specific output failure.
In particular 0xc00d36fa means that the sink could not be created.
That alone does not identify the missing component. Report
`ErrorKind::OutputUnavailable` and retain the original HRESULT.
A backend can still take over before ready. If all attempts refuse,
an absent optional GStreamer plugin no longer hides the output error.
A device loss after ready is final, avoiding playback restarting on
another backend. See Microsoft's [Media Foundation errors](https://learn.microsoft.com/en-us/windows/win32/medfound/media-foundation-error-codes)
and [windows-rs bindings](https://docs.rs/windows/0.62.2/windows/Win32/Media/MediaFoundation/constant.MF_E_CANNOT_CREATE_SINK.html)
(MIT or Apache-2.0). No third-party source copied.

The native probe uses the lab's `--probe-audio` mode to report the
opening error kind without a panic. On Windows run the normal probe
first with mpv null output. Then install GStreamer separately and run

```sh
python experiments/e40-native/probe.py --windows-audio
```

This audio-only check requests WASAPI from mpv and repeats the same
verified file through gpui-av's platform selection. Inspect the actual
backend. Reject any picture submission or unmounted video replacement.
It is possible for GStreamer to advance the clock through a dummy audio
sink. A successful run proves neither audible output nor a working
physical endpoint. The two attempts are independent. Preserve exit 3
and individual errors when either fails.

The [first Windows output test](https://github.com/karyalabs/gpui-av/actions/runs/49220324775/job/151420229209)
reported OutputUnavailable with the Windows audio service running.
mpv timed out opening WASAPI. After installing GStreamer the GPUI
session was still loading at the sample boundary. The old assertion
lost that trial. The probe now waits up to 20 seconds for Playing
before a three-second warmup and the ten-second active sample.
Keep the initial wait in the startup measurement. Standard E11 and
E43 timing remains unchanged.

## Cold startup and Windows fallback on fcfdb2a

[Windows job](https://github.com/karyalabs/gpui-av/actions/runs/49222828100/job/151428180706)
and [macOS job](https://github.com/karyalabs/gpui-av/actions/runs/49222828100/job/151428181134).
The single attempts below include every completed audio measurement.
See [Windows records](windows-audio.jsonl) and [macOS records](macos-audio.jsonl)
for the errors too. CPU relative to one core. RSS in MiB. Timings in ms.

| Host and route | CPU | RSS | Startup | Paused CPU | Seek | Released RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Windows mpv 0.41 null | 0.63% | 95.84 | 594 | 0% | 0 | — |
| Windows gpui-av GStreamer fallback | 2.03% | 55.53 | 7555 | 0% | 15.97 | 55.51 |
| macOS mpv 0.42 null | 2.14% | 126.05 | 1487 | 1.43% | 47.03 | — |
| macOS gpui-av AVFoundation | 1.56% | 43.52 | 595 | 0.88% | 1.49 | 43.66 |

Windows reported OutputUnavailable after 2621 ms before the GStreamer
installation. The explicit mpv WASAPI attempt timed out. The longer
startup gate exposed a working GStreamer clock after fallback, with
zero picture submissions or replacements. This includes the failed
native attempt and cold initialization. Speaker output remains unverified.
A zero may reflect timer resolution. The route and event differences
above still preclude a ranking.

Windows Media Foundation video submitted 240 pictures over 240
intervals with zero reported drops at 57.57% CPU and 85.63 MiB RSS.
All 20 paused seeks produced the requested timestamp, p95 73.05 ms.
mpv gpu-next software decode used 342.50% CPU and 126.21 MiB RSS
with 79 renderer drops. Neither hardware nor audio routes were matched.

macOS mpv closed IPC. GPUI returned after 11.65 seconds with 283
submissions and 29 losses across 312 picture intervals. Peak measured
clock difference reached 1424 ms. Exclude this failed timing sample.

## Native frame move verification

[Windows job](https://github.com/karyalabs/gpui-av/actions/runs/49228075502/job/151445164575)
and [macOS job](https://github.com/karyalabs/gpui-av/actions/runs/49228075502/job/151445164213)
on 6ed1ba0. See [Windows](windows-move.jsonl) and
[macOS](macos-move.jsonl) for all attempts. The [E47](../e47-frame-move/)
ownership change affects Media Foundation images. AVFoundation already
uses surfaces. Single hosted runs on different machines cannot establish
speedups or hardware acceleration.

On Windows the Media Foundation video path submitted 240/240 pictures
with zero reported drops, 46.66% CPU and 82.63 MiB RSS. First picture
2492 ms, paused CPU 0.78%, 20/20 exact seeks, p95 58.23 ms, released
RSS 65.13 MiB. mpv gpu-next software decode reported 47 drops. Native
audio-only again reported OutputUnavailable. WASAPI timed out. GStreamer
fallback reached Playing after 7.49 s, with 1.09% active CPU and 55.21
MiB RSS. No verified physical speaker output.

On macOS mpv video closed IPC. AVFoundation submitted 515 pictures
without reported drops across 515 intervals. The ten-second timer
returned after 21.47 s. The start and end snapshot reads both took
under 50 µs. Preserve this as a timing failure and investigate timer
scheduling independently from frame delivery. AVFoundation audio-only
used 1.48% CPU and 43.47 MiB RSS, with no video submissions.

## Separate timer completion from foreground resumption

The hosted macOS overrun above happened between two fast snapshots.
In `--probe-lifecycle`, let a GPUI background task observe completion
of the ten-second timer and record elapsed nanoseconds there. On return
to the foreground record the remaining wait. The first interval includes
timer scheduling and background task dispatch. The second includes task
completion and foreground scheduling. The extra task can itself affect
scheduling. Ordinary lifecycle and benchmark modes await the original
timer directly.

Reject wall or media time outside 9.5 to 10.5 seconds independently.
Retain both intervals and the failed attempt. The split should sum to
the reported wall time. Never divide work from a late run by ten.

For a separate macOS diagnostic with the same build and sample, run
`python experiments/e40-native/probe.py --timing`. This runs four fresh
processes in ABBA order, without and with a temporary GPUI App Nap
guard. Each run uses the same mounted muted player and stops after
the active interval. The guard spans the two snapshots and the wait.
It never changes production playback, idle or seek policy. A request
does not prove the OS would have throttled playback. On Linux this is
a harness check only.

Credit Zed Industries and GPUI contributors for
[BackgroundExecutor](https://docs.rs/crate/gpui-pre/0.3.16/source/src/executor.rs)
and the [Apple dispatcher](https://docs.rs/crate/gpui-pre-apple/0.3.16/source/src/dispatcher.rs)
for the activity guard and timer. Verified both 0.3.16 manifests specify
Apache-2.0. This probe calls those public APIs. No third-party source
copied. Existing E13 and E40 media and reference credits apply.

## Hosted timing results

Run ee5dcd7, [macOS job](https://github.com/karyalabs/gpui-av/actions/runs/49233692132/job/151463357404)
and [Windows job](https://github.com/karyalabs/gpui-av/actions/runs/49233692132/job/151463357100).
The [macOS records](macos-timing.jsonl) and [Windows records](windows-timing.jsonl)
include the failed attempts. All six GPUI video intervals passed both
the wall and media clock checks. Both lifecycle runs delivered 20/20
exact paused seeks. These hosted runs used different systems and
unmatched audio routes. No cross-platform ranking or GPU inference.

| Lifecycle | macOS arm64 AVFoundation | Windows AMD64 Media Foundation |
| --- | ---: | ---: |
| Wall seconds | 10.0061 | 10.0148 |
| Background completion beyond 10 s, ms | 6.047 | 14.735 |
| Foreground wait ms | 0.061 | 0.062 |
| CPU % of one core | 14.43 | 20.75 |
| Active RSS MiB | 62.98 | 83.95 |
| Submitted / packet intervals | 239/240 | 240/240 |
| Reported drops | 1 | 0 |
| First picture ms | 1302 | 2499 |
| Paused CPU % | 0.73 | 0.00 |
| Seek p95 ms | 204.55 | 51.94 |
| Released RSS MiB | 63.19 | 65.08 |

The macOS lifecycle peak picture clock difference was 51.57 ms.
Windows supplied no equivalent value. A zero CPU reading can reflect
timer resolution. macOS mpv video lost its IPC connection. Windows
mpv software decode with gpu-next used 348.28% CPU and 127.99 MiB
with 22 renderer drops. Do not equate its counters with submissions.

| Mac timing trial | Background late ms | Foreground wait ms | CPU % | RSS MiB | Pictures | Drops |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A, ordinary | 12.162 | 0.699 | 12.82 | 70.92 | 240 | 0 |
| B, guard | 33.240 | 0.036 | 12.45 | 71.25 | 241 | 0 |
| B, guard | 42.182 | 0.611 | 13.18 | 71.41 | 241 | 0 |
| A, ordinary | 50.534 | 112.058 | 13.81 | 71.34 | 244 | 0 |

The last sample was 162.59 ms late, with most of the wait after
background observation. The previous multi-second delay did not
recur. Two attempts per condition cannot isolate App Nap. Keep the
production activity policy unchanged. Test on a physical Mac with
known foreground and background conditions.

AVFoundation audio used 1.24% CPU and 43.47 MiB, reaching Playing
after 548 ms. Windows again reported OutputUnavailable after 2.51 s.
mpv WASAPI timed out. The GStreamer fallback recorded StartupTimeout
at 39.91 s. Earlier fallback successes did not repeat. A startup
deadline checked on the foreground thread cannot bound synchronous
work or delayed callbacks. Trace open and state transitions separately.

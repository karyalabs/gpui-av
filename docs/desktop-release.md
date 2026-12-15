# Desktop release checks

0.1.0 is in preparation. The version in Cargo.toml identifies the candidate.
Publication stays disabled. Do not use a crates.io version until release.

## Routine verification

From the repository root, use Python 3 and a current local `origin/main`.
The target is **under three minutes** with cached dependencies, builds and
sample media. Cold builds and downloads can take longer. Keep the cache
between edits. Use the prerequisites below for packaged playback.

```sh
python3 scripts/verify.py --plan
python3 scripts/verify.py
```

The default compares the working tree with the merge base of HEAD and
`origin/main`. It includes committed branch work, staged edits, unstaged
edits and untracked files outside Git's ignore rules. After checking the
branch once, use `python3 scripts/verify.py --base HEAD` for just the next
uncommitted edit. Use `--units` to skip packaged playback during iteration.
On a prepared Mac, `CARGO_NET_OFFLINE=true GPUI_AV_CHECK_HEAP=1 python3 scripts/verify.py`
adds native heap inspection when lifecycle checks are selected.

The [selector](../scripts/verify.py) combines the affected checks across
files. Local runs use the host platform. Review the printed plan for
other systems and the Linux decoder and private PulseAudio checks in CI.

| Changed area | Routine checks |
| --- | --- |
| Documentation and recorded measurements | Selector tests only |
| Lab, web or controls | Affected host Rust tests, no desktop playback |
| AVFoundation or Media Foundation | Native tests and packaged playback on the affected OS |
| AVFoundation track selection or HTTP loading | Track fixture or loopback requests respectively |
| GStreamer | Linux transport, decoder and output, plus Windows fallback audio and lifecycle for shared code |
| Remuxer | Remux and web host tests, macOS and Windows consumers |
| Core player, platform facade or workspace pins | All desktop consumers and applicable native tests |
| Network, track or Linux fixture scripts | Corresponding scenarios only |

The required `ci` job runs the selector tests even on docs changes.
Pull requests use the full branch diff. Desktop consumer calls the
native workflows when selected. Changes to those workflows exercise
their own native tests. Start Windows manually for the windowed benchmarks.
The manual Desktop consumer run covers all three platforms and 250 lifecycle
cycles. Neither manual workflow starts an hour of playback.

## Optional sustained playback

Reuse the [recorded hour](#macos-device-run-2026-12-15) for unrelated
changes. For a timing or rendering change, start with a visible 60-second
sample. Extend to 5–10 minutes to investigate a trend. Reserve an hour for
an explicit endurance investigation, such as slow resource growth or
cumulative drift. Keep the lab uncovered and record the actual duration.
A short run cannot establish hour-long stability.

```sh
# Generate once if needed, in a fresh fixture directory.
bash scripts/make-clips.sh clips
clip=clips/h264-1920x1080-60fps.mp4
cargo run --release --locked -p gpui-av-lab -- --soak 60 "$clip"
```

To opt into **60 minutes**, explicitly replace `--soak 60` with
`--soak 3600`. The lab loops muted. Repeat physical listening and visible
sync checks when investigating presentation or sound changes. Record only
observations confirmed by the person watching and listening.

## Build a consumer from the packages

Run from a fresh checkout with Rust 1.100.1 and the platform prerequisites
from the [README](../README.md). The script uses Bash, tar and cmp. On
Windows run it in Git Bash.

```sh
bash scripts/check-packages.sh
```

Cargo 1.100.1 can report “no hash listed for gpui-av” when verifying
unpublished siblings from its own temporary registry. The script builds
the tarballs with Cargo in a disposable copy, extracts them into a second
workspace and compares each MIT notice against the repository license.
It builds the normalized packages together, then builds the video and
audio examples and a transport check as a separate application with
one media dependency. Only the eight unpublished gpui-av packages are
resolved locally. The consumer uses the stock GPUI registry packages.
The check rejects a controls dependency in the consumer graph.

The lab is excluded. Platform-specific code remains conditional, so each
desktop OS must build its own packages. The script honors CARGO_TARGET_DIR.
For a disconnected build, cache dependencies on the same OS with
`cargo fetch --locked` and run the check once while connected. Then use
`CARGO_NET_OFFLINE=true bash scripts/check-packages.sh`. Keep the toolchain,
system libraries and local media available.

## Exercise transport

Use [Big Buck Bunny](https://www.bigbuckbunny.org/) © 2008 Blender
Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
FFmpeg creates a local mono excerpt of its soundtrack for the voice test.
No codec, video or soundtrack ships with the library.

```sh
bash scripts/fetch-real-clips.sh --sample
clip='clips/real/Big Buck Bunny.mp4'
ffmpeg -v error -i "$clip" -map 0:a:0 -t 8 -ac 1 -ar 44100 -c:a pcm_s16le voice.wav
bin="${CARGO_TARGET_DIR:-target}/debug"
"$bin/desktop-smoke" video "$clip"
"$bin/desktop-smoke" audio voice.wav
```

Both runs use the application event loop with no window. They check
metadata, mute and volume state, clock progress, pause, seek completion,
resume, looping, end, explicit close and release of the GPUI entity.
The transport sequence follows [Matty’s authenticated attachment test](https://github.com/karyalabs/matty/blob/e1b153a/crates/matty-app/tests/media_attachments.rs)
by Karya Labs ([MIT, © 2026 Aryakumar Jha](https://github.com/karyalabs/matty/blob/e1b153a/LICENSE)).
This independently implemented host uses the platform event loop in
place of the application test executor.

The [desktop workflow](../.github/workflows/desktop.yml) runs these
checks on each selected OS. A passing muted check cannot verify
speakers, lip sync or the visible picture. On a machine with sound and
a display, run `"$bin/play" "$clip"` and `"$bin/listen" voice.wav`.
Check first picture, sound, pause and resume, end and dismissal.
Record the OS, backend, device and remaining gaps in the release checklist.

## Consumer evidence

- [Matty #1995](https://github.com/karyalabs/matty/pull/1995) exercises
  Matty's sync download and playback API with an authenticated test endpoint.
- [Matty #1996](https://github.com/karyalabs/matty/pull/1996) connects the
  main window and composer to a single preview. Linux fixture checks
  covered the saved card, local composer, scrolling away and back, seek,
  switching to audio, Escape and Close. The video file descriptor was
  absent after Escape. See the PR for the before and after captures.
  A second test used a disposable Mattermost 10.5 server on loopback.
  The seeded user posted both files. Anonymous requests were denied,
  authenticated sync downloaded identical bytes, then both local files
  played after logout. A main window test opened the saved media and
  checked dismissal and pending request cancellation on channel and
  server changes. See [Matty setup](https://github.com/karyalabs/matty/blob/666b0ea/docs/PINS.md#check-against-the-local-mattermost-server).
  Matty's own GPUI overrides apply to this evidence.
- The [Matty retest](https://github.com/karyalabs/matty/commit/666b0ea23cc6c9b2774b9057bb3314d40530f19a) on Linux with [gpui-av cf77f81](https://github.com/karyalabs/gpui-av/commit/cf77f8129eeabc6384a52fef4e63088645a9b92f)
  resolved all eight media libraries to 0.1.0 and one GPUI runtime
  (Matty's ccda7dc). All 860 enabled application library tests passed.
  The focused preview run passed eight tests including both media types,
  stale completions, retry and retained handles. Both mock and live
  attachment runs passed two tests each. These runs used the decoder
  with muted output. The earlier visual check used b4f2eb5.
  Matty's pin and [the squash merge](https://github.com/karyalabs/gpui-av/commit/cc6e180cd9a3ce054f81b5faff610c906371c941)
  have the identical Git tree 5516dcf.

- [Matty 130b74d](https://github.com/karyalabs/matty/commit/130b74deb29ba17b0ca7a0d2290cd594cce1b059)
  moved to [gpui-av 15a4287](https://github.com/karyalabs/gpui-av/commit/15a4287da911337ea2455ab30ba39d93da76333e)
  for GStreamer 1.28 support. The same Linux application, preview and
  attachment checks passed again, including a fresh seeded server.
  Clippy, formatting and the dependency isolation checks passed.

### Attachment access after logout

The [main-thread device test](https://github.com/karyalabs/matty/blob/5510f673d9de7021d0e1981a6c725eebf48b9a69/crates/matty-app/tests/media/device.rs)
ran with gpui-av `bcecad5` on Debian 13 and GStreamer 1.26.2. Both
the mock run and a fresh seeded Mattermost 10.5 run passed. Follow
[Matty’s setup](https://github.com/karyalabs/matty/blob/5510f673d9de7021d0e1981a6c725eebf48b9a69/docs/PINS.md#check-against-the-local-mattermost-server)
with a disposable server and the MP4 and WAV above.

For each format, the test posted a file, checked anonymous denial and
downloaded it with a second session through Matty’s sync engine. After
logout, the downloading session received HTTP 401 for the same file.
The posting session still fetched the original bytes before deleting
the post. The saved copy matched exactly and played after both sessions
signed out. Seeking, switching from video to voice while retaining the
old handle and closing the replacement passed. The test used muted
playback. It verifies the server revoked access while previously saved
local files remained playable. It does not exercise a live UI sign-out.

At [Matty 129364e](https://github.com/karyalabs/matty/commit/129364e70cc8c75f906eef3e531c0184ce26a161)
the Linux library suite passed 862 tests with none ignored, including
eight preview and channel checks. The follow-up at `5510f67` changed
the live test and its instructions only. The new two-session check
ran on Linux. See the [Mac retest](#macos-retest-at-bcecad5) for the
main-thread fix and local UI results.

## Candidate changes

The platform crate provides `media_player` and `audio_player` without
controls. Hosts can opt into `gpui-av-player` for controls and one active
attachment with `release_on_close`. The libraries remain experimental.
See the [checklist](spec.md) for outstanding work before release.

## Network sources

Use `Source::url(url).header("Authorization", value)` for authenticated
HTTP(S). The player rejects malformed headers before opening a backend.
Keep Range under the backend's control. Credentials should only reach
the source origin, including after redirects. GStreamer requires libsoup 3
for this path. Without it authenticated requests fail as unsupported.
The AVFoundation HLS path with headers needs a URL ending in .m3u8.
Source debug output omits URLs and header values. Avoid logging URLs
or raw diagnostics from other tools and system decoders.

After building the packages and fetching the sample, run
`python3 scripts/check-network.py`. It starts a loopback-only test server,
checks an invalid token, exercises same-origin and cross-origin redirects,
and plays a short HLS VOD remux. A separate case holds response headers while the host closes
the player and starts another file. The server then attempts a late
401 response. The replacement must keep playing, the old player must
stay closed and its weak handle must expire. This checks application
cancellation. A native request can finish in the background. The
GStreamer tests also check cancellation of a stalled body and headers.

The script checks server requests for ranges
and credential routing. The harness uses only dummy credentials. It
does not establish adaptive switching, live streaming or arbitrary
network proxy support.

On Linux with GStreamer 1.26.2, the fixed-proxy check passed on the
packaged host. To reproduce it, set `http_proxy=http://127.0.0.1:1` and
`no_proxy=127.0.0.1,localhost` for that command. The intentional dead proxy
exposes HLS segments that accidentally leave loopback.

Run `bash scripts/check-linux.sh` for the Linux decoder tests. It uses
the same MP4, FFmpeg and the [existing track fixture](../experiments/e27-tracks/fixture.sh)
to cover seek, looping, embedded captions, track selection, missing files
and standalone audio. The runner needs GStreamer base, good, bad and
libav plugins, libsoup 3, FFmpeg and sha256sum. A passing assertion does
not rule out native diagnostics. Inspect stderr for critical errors.

## Alternate audio and embedded captions

Run `bash scripts/make-desktop-tracks.sh "$clip" tracks.mp4`, then
`"$bin/desktop-smoke" tracks tracks.mp4`. This adapts Karya Labs’
[E27 fixture](../experiments/e27-tracks/fixture.sh) under the project’s
[MIT license](../LICENSE). The same eight-second MP4 contains two AAC
tracks and a timed text cue. The test selects the other audio track,
checks the actual caption text and disables it during the cue. It checks
the reported audio selection. Checking the decoded signal or listening
to the track requires a separate test.

## Decoded audio after switching

After fetching the sample, run `bash scripts/check-linux.sh` from the
workspace root. The Linux decoder suite uses the [E30 harness](../experiments/e30-audio/README.md)
and its generated fixture. The selected track index can be correct while
the old sound continues. The check reads decoded PCM from a temporary
file descriptor and verifies 320 Hz and 640 Hz tones across a loop.

The eight cases cover both directions, immediate and one-second switches,
and audio alone or with unmounted video. Each case checks four 200 ms
windows. Silence, a wrong tone, a missing window or a critical diagnostic
fails the run. This is a local-file check. It does not measure a physical
output or the precise length of a switch interruption.

## Repeated attachment lifecycle

Run `"$bin/desktop-smoke" lifecycle "$clip" voice.wav` in one process.
Each cycle opens a missing file, then video and standalone audio.
When selected, routine checks use ten cycles. For the
extended release check, start the Desktop consumer workflow manually
in GitHub Actions. It runs 250 cycles on each desktop platform. To run
the same check locally, set `GPUI_AV_CYCLES=250` in the environment.
The host rotates between closing during seek, closing immediately after
play and dropping the last handle during seek. Retained handles must stay
closed, failures must keep their error and every weak handle must expire.
Linux also checks for remaining descriptors to the two media files and
prints process memory, file descriptor and thread counts. These short
runs catch retained players and files. They cannot establish a long-term
memory ceiling or audible silence.

On macOS, opt into the native allocation check with
`GPUI_AV_CHECK_HEAP=1 "$bin/desktop-smoke" lifecycle "$clip" voice.wav`.
This requires permission for `/usr/bin/heap` to inspect the test process.
After the last cycle the host gives the event loop two seconds to drain,
then checks for surviving `AVPlayer` and `AVPlayerItem` instances. A weak
GPUI handle can expire while a pending seek still holds its native item.
Use the standalone host so no other player contributes to the count.

### Extended Linux lifecycle check

After the package build and fixture setup, run the following in Bash.
Use the same binary for the entire run so that a process restart cannot
hide retained resources.

```sh
set -o pipefail
GPUI_AV_CYCLES=1000 "$bin/desktop-smoke" lifecycle "$clip" voice.wav | tee lifecycle.log
```

On Debian 13 with GStreamer 1.26.2, the packaged consumer built at
`bcecad5` released all 3,000 GPUI players in 1,000 consecutive cycles.
Neither fixture remained open at shutdown. Each cycle ended with 16
file descriptors and 18–21 threads. The first and last 100 cycles had
median resident sizes of 106.6 and 106.7 MiB respectively. The largest
end-of-cycle sample was 123.1 MiB and the last sample was 104.8 MiB.

This was a muted, windowless run lasting 9 min 17 s with a private
48 kHz PulseAudio null sink. A monitor reader was attached after about
45 cycles to keep the sink active. Its output was discarded. Timing
depends on sink scheduling. These samples cover repeated teardown and
recovery, and cannot establish a long-term memory bound, audible silence
or behavior under sustained video rendering.

## Asynchronous track selection

GStreamer 1.28 commits input changes on a streaming thread. A host should
observe the selected track in later player updates. Reading the index
immediately after requesting a switch can still return the previous one.
The Linux test checks the confirmed index and the cue itself. For local
text switches gpui-av flushes before requesting a new input on 1.28 and
later, keeping the original order for synchronous selectors.

This adaptation follows the behavior of GStreamer 1.28.2
[input-selector](https://github.com/GStreamer/gstreamer/blob/1.28.2/subprojects/gstreamer/plugins/elements/gstinputselector.c#L1520-L1678)
by Julien Moutte, Ronald S. Bultje, Jan Schmidt, Wim Taymans, Andy Wingo,
Nokia Corporation, Sebastian Dröge and contributors, and
[playbin](https://github.com/GStreamer/gstreamer/blob/1.28.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c#L3124-L3188)
by Wim Taymans, Sebastian Dröge, Collabora Ltd. and contributors.
The [property watch API](https://gstreamer.freedesktop.org/documentation/gstreamer/gstelement.html#gst_element_add_property_notify_watch)
delivers confirmations over the existing bus. Both upstream source headers
specify LGPL-2.0-or-later. The Rust implementation uses the installed
library through its public API. No GStreamer source is included.

## Linux sound server check

After the package build and sample download, install PulseAudio,
`pulseaudio-utils`, `gstreamer1.0-pulseaudio`, `gstreamer1.0-tools` and
FFmpeg. Run `python3 scripts/check-output.py` on Linux. It starts a private
PulseAudio server with one virtual sink and a local socket. Its monitor
captures only that sink. The test uses the normal packaged audio and
video players. It checks the last 250 ms of each phase for the expected
level and frequency or silence. This checks settled output, not the time
to silence or physical speaker output.

The fixture uses the Big Buck Bunny video credited above with a generated
640 Hz tone and a separate 320 Hz WAV. The frequency check adapts the
[decoded tone test](https://github.com/karyalabs/gpui-av/blob/9d40e51bbd01b4f6c07d2c034a55d60ba2f9f3d3/experiments/e30-audio/check.py)
from Karya Labs’ gpui-av audio switching work ([MIT](../LICENSE)).
After replacing the voice with the movie, the test starts another voice
alongside the movie. Both tones must be present at full level (within
15% of the reference amplitude). Muting the movie must leave the voice
playing. Unmuting must restore both tones. Closing the voice must leave
the movie playing. Closing the last player must silence the monitor.
All three handles stay alive until the final check.
The temporary files and sound server are removed after the run.

## Picture and sound cues

Use the 640×360 Big Buck Bunny sample credited above. This command
requires FFmpeg with libx264. It takes the first 15 seconds, adds a
square at the center and replaces the soundtrack with quiet tone bursts.
The square turns white for 250 ms with each tone at 2, 4, …, 14 seconds.

```sh
ffmpeg -v error -nostdin -i 'clips/real/Big Buck Bunny.mp4' \
  -f lavfi -i 'sine=frequency=880:sample_rate=48000:duration=15' \
  -t 15 -map 0:v:0 -map 1:a \
  -vf "drawbox=x=280:y=140:w=80:h=80:color=black:t=fill,drawbox=x=280:y=140:w=80:h=80:color=white:t=fill:enable='gte(t,2)*lt(mod(t,2),0.25)'" \
  -af "asetnsamples=n=480,volume='if(gte(t,2)*lt(mod(t,2),0.25),1,0)':eval=frame" \
  -c:v libx264 -preset fast -pix_fmt yuv420p -c:a aac sync.mp4
"${CARGO_TARGET_DIR:-target}/debug/play" sync.mp4
```

Play once through, then repeat with a two-second pause about a second
after the third cue. Expect seven pairs each time. Check for missing or
doubled cues, a consistent delay, growing drift or a change after resume.
Report when each issue occurs and which output leads.

### Linux virtual output observations

On Debian 13 with GStreamer 1.26.2 at `6e2df29`, the packaged stock GPUI
example presented all seven pairs in each run. Positive values mean
the virtual picture was observed after the sound monitor delivered audio.

| Run | Picture minus audio in ms, in playback order |
| --- | --- |
| Continuous | 44, 15, 15, 16, 37, 68, 28 |
| Two-second pause after cue 3 | 27, 42, 20, 47, 24, 30, 20 |

A local probe used a monotonic clock for both observations. It read the
center pixel of a 1024×640 Xvfb display every few milliseconds with
XGetImage (all RGB channels above 220). A second thread read 5 ms blocks
from the private PulseAudio monitor at 48 kHz (mono signed 16-bit,
absolute peak above 500). Both ignored repeats within one second.
Intervals between the last dark sample and first bright sample were
3–6 ms. An earlier full-screen sampler saw a 185 ms offset with sampling
gaps up to 243 ms. The smaller probe did not reproduce that offset.

These are single runs. Capture buffering, software rendering and scheduling
affect the observations. They cannot establish speaker or panel timing.

## Native audio transport

With the packaged consumer and eight-second PCM WAV above, set a comfortable
listening level before running this **audible** check. It starts at 25%
player volume, pauses, seeks near the end, resumes, loops once and closes.
The normal CI command `audio` stays muted and permits fallback.

```sh
target/debug/desktop-smoke device-audio voice.wav
```

On Windows use `target\debug\desktop-smoke.exe device-audio voice.wav`
in PowerShell. This mode checks the backend during playback and at the
end. Windows requires `mediafoundation`, macOS requires `avfoundation`
and Linux requires `gstreamer`. Record the backend line and exit status.
An exit code of zero verifies transport only. Separately confirm sound,
the loop and silence on exit. For Windows Server over Remote Desktop,
check that Media Foundation is installed and that the session has a
playback endpoint. Select **Play on this computer** in the client's remote
audio settings before connecting. Record redirected audio separately
from local speaker tests. Remote buffering can affect timing.

## Device checks

Use a machine with a display and an active audio output for each desktop
OS. Record the Git revision, OS, decoder and output device with the
result. Keep fallback results separate from native playback.

1. Run the packaged `play` example with the sample above. Check the first
   visible picture, motion and sound. Click to pause and resume. Check
   [picture and sound cues](#picture-and-sound-cues) before and after pause.
2. Run `"$bin/listen" voice.wav`. Confirm sound plays without a window,
   ends at the expected time and stops immediately on exit. On Windows
   check the native path on a machine with Media Foundation and audio.
3. In Matty open both the posted and composer files. Seek during playback,
   mute, unmute and vary volume. Switch directly between the files and
   verify only one is audible. Scroll away and back, dismiss with Escape,
   change channel and sign out. Verify silence after each dismissal.
4. Repeat the sequence with a failed download between successes. Check
   for a responsive window, released files and sustained growth in
   process memory. Record any dropped sound, drift or late preview.

Attach results to the [release checklist](spec.md#release-checklist).
Keep a failed or unavailable device check open. A passing transport log
alone cannot confirm the display or speaker output.

### macOS device run, 2026-12-14

Tested `4cf4ebc` and the cleanup fix on an M4 Max MacBook Pro running
macOS 27.3 (26C60), with the built-in Liquid Retina XDR display and
MacBook Pro Speakers selected at 48 kHz. Rust 1.100.1 built all eight
packages and the stock GPUI 0.3.16 consumer. Playback used AVFoundation.

**Startup and sound.** One capture showed Loading while sound advanced.
A Music permission prompt was reported during testing. Its timing is
unknown. After removing a trial activation call, we ran the packaged
player five more times. The first launch showed black for about six
seconds and missed three flashes. Video recovered before the window
gained focus. No modal dialog was detected during the delay. Window
coverage was unknown. The next four launches showed picture within
0.5 s. Two short runs captured all three expected pairs each. The two
full runs are below. The startup delay remains unexplained. The example
keeps its original focus behavior.

The native close button exited successfully. The windowless `listen`
example finished an eight-second mono excerpt. With a quiet 1379 Hz
marker in a second WAV, the process finished at 8.32 s. The marker
disappeared on completion and on termination at 4 s. Other system
audio was present, so this check applies only to the marker.

**Synchronization.** A temporary ScreenCaptureKit probe compared the
center pixel of the window (green above 220) with the first 20 ms audio
block above 0.01 RMS using sample presentation timestamps. Both runs
captured seven flashes and seven tones. In the pause test two pairs
appeared before the title-bar click that brought the player forward.

| Run | Picture minus audio in ms, in playback order |
| --- | --- |
| Continuous | 69, 57, 57, 57, 57, 57, 57 |
| Two-second pause after cue 3 | 61, 55, 70, 69, 60, 71, 64 |

Captured picture consistently followed sound. Block boundaries, refresh
and capture latency affect these observations. Physical lip sync and
speaker output remain unverified. A separate muted 1080p60 run reported
3,558 frames presented, zero dropped and 13.93 ms maximum drift between
frame timestamps and the player clock. That measures a different interval.

**Transport and cleanup.** MP4 and WAV passed pause, seek completion,
resume, looping, end and close. The track check selected alternate audio
and showed and cleared Orchard. Authenticated loopback made 22 requests.
Before the fix, ten cycles released every GPUI entity but left seven
AVPlayerItems after two seconds. Cancelling pending seeks before detaching
the item left zero native players and items after both ten and twenty
cycles. In a separate 110-cycle run all 330 GPUI entities expired. Samples
around 5, 25 and 49 seconds each found one native item during playback
and physical footprints of 35.0, 35.5 and 23.0 MB. The original run had
7 and 34 items at the first two samples. Longer stability runs remain open.

**Matty.** A disposable build of [Matty 130b74d](https://github.com/karyalabs/matty/commit/130b74deb29ba17b0ca7a0d2290cd594cce1b059)
used gpui-av `15a4287` and GPUI `ccda7dc`. Its preview fixtures supplied
a 640 Hz MP4 and 320 Hz WAV as saved cards and composer paths. Both
opened after scrolling away and back. Seeking advanced picture and audio
timelines. Halving volume lowered captured video audio RMS from 0.0132 to
0.0067. Mute, Escape and Close gave silent intervals. Neither file appeared
in `lsof` after dismissal. A fixture called `open_saved` during playback
and injected a failed download. The current tone continued through the
failure and subsequent opens replaced it with the expected tone.

The standard attachment test failed AVFoundation's main-thread check.
Both files passed the mock download and playback assertions with a
temporary main-thread harness servicing the macOS run loop between polls.

### macOS retest at bcecad5

On 2026-12-14 the same Mac ran gpui-av
`bcecad5ad7b5cb07a1a66e9c6e58acdd1213cd06` including [#144](https://github.com/karyalabs/gpui-av/pull/144).
The eight packaged crates built with stock GPUI 0.3.16.
No activation or renderer change was applied.

**Startup.** [E67](../experiments/e67-macos-startup/README.md) includes
the probes, isolated instrumentation patch, per-launch data and replay
instructions. For 30 uncovered GPUI launches the median, p95 and maximum
time to first surface were 318, 970 and 1079 ms. From source open they
were 192.5, 220 and 230 ms. With the window covered for six seconds,
all ten launches continued to decode and advance the player clock before
their first paint. The first surface followed reveal by 24 ms median,
33 ms maximum. Direct AVPlayerLayer was ready within 311 ms under cover.
These controlled results explain why audio can advance before a covered
GPUI window paints. The earlier six-second event lacked coverage data.
A check of retained macOS permission logs for 22:57:44–22:58:04 local
time found prompt policy checks and no Music match. This cannot rule
out a prompt or establish its timing. No permissions were reset.

**Stock player synchronization.** The same cue file had its video
copied and its AAC re-encoded with `-af volume=0.22` for quiet playback.
Using the thresholds above, both runs captured all seven pairs. Two
other observation attempts (one UI and one continuous) returned no
samples and were stopped and repeated. The cause of those probe stalls
is unknown. The separate E67 startup matrix had no missing streams.

| Run | Picture minus audio in ms, in playback order |
| --- | --- |
| Continuous | 48, 39, 38, 38, 38, 38, 38 |
| Pause after cue 3 and resume | 55, 38, 47, 32, 42, 44, 42 |

The captured offset stayed positive without a growing trend. The audio
level and encoding changed, so the smaller numbers do not establish an
improvement. The windowless packaged `listen` exited successfully after
17.10 s for a 16 s PCM WAV. Physical lip sync remains unmeasured.

The [stock 1080p60 benchmark](../experiments/e67-macos-startup/benchmark.json)
presented 3,562 frames in 59.51 s with zero drops and 12.06 ms maximum
frame-to-clock drift. First frame took 197.82 ms and seek took 91.63 ms.
CPU was 44.29% and memory 111.5 MB. This was a separate muted run.

**Transport and cleanup.** MP4, WAV, track and caption checks passed
again. The authenticated loopback check passed with 22 requests.
With `GPUI_AV_CYCLES=110 GPUI_AV_CHECK_HEAP=1`, all 330 GPUI entities
expired and the two-second shutdown check found zero AVPlayers and zero
AVPlayerItems. Heap samples around 5, 25 and 49 s showed 1, 0 and 0
items with footprints of 40.9, 39.7 and 29.2 MB. RSS peaked at 82.75 MiB
and ended at 81.74 MiB. CPU averaged 8.69% over 59 samples
at roughly one-second intervals after startup. The run overlapped startup probes. Footprint and RSS differ,
and these short samples do not establish long-term stability.

**Matty.** [Preview PR #1996](https://github.com/karyalabs/matty/pull/1996)
at `ccdc8c6570d0c8ce811a3f8dd91b3b7b1b7e9fde` pinned both media crates
to the revision above with one Matty GPUI revision
`ccda7dc2d4a704f72a9b703287551fca85d31207`. The main-thread device test
passed. Running the ignored preview tests exposed one remaining
AVFoundation open on a test worker. [129364e](https://github.com/karyalabs/matty/commit/129364e70cc8c75f906eef3e531c0184ce26a161)
moves native retained-player replacement and dismissal coverage into
`media_device -- --play`. The ordinary dialog tests use a fixture
backend. On retest all 858 app unit tests passed, including eight
preview/channel cases, with none ignored. The authenticated attachment
test and native device run passed, including a seek to 3 s and resume.
Two sync download tests covered successful saving and HTTP 404 cleanup.

A disposable preview build of the same application code used in-memory
settings, no account and local 640 Hz MP4 and 320 Hz WAV fixtures.
The saved cards and composer previews opened after scrolling away and
back. Seeking showed 12 s on the movie and 11 s on the WAV.
In the repeat UI capture, moving the player volume slider to half
reduced mean movie RMS from 0.01322 to 0.00657. Mute produced silence
and unmute restored playback. Escape and Close also produced silence.
After dismissal neither file was open and the heap contained no AVPlayer
or AVPlayerItem.

A second fixture called the real window handlers at 2.2 s intervals.
An injected failed download left the 640 Hz tone playing. Opening audio
replaced it with 320 Hz. Changing channels silenced playback, reopening
video restored 640 Hz and sign-out left silence through the end of
capture (over 13 s). The dialog was closed after both transitions.
After sign-out neither media file was open and the heap contained no
AVPlayer or AVPlayerItem. Failure injection and the HTTP 404 test were
separate. The authenticated endpoint was a mock. No seeded Mattermost
server, live session revocation, upload or real post was exercised.

### macOS device run, 2026-12-15

Tested `dc302a927a10d2c1d862d84dae0b385d421cfe2c` on an Apple M4 Max
MacBook Pro with 48 GiB running macOS 27.3 (26C62). All eight packages
built with Rust 1.100.1 and stock GPUI 0.3.16. The packaged host reported
AVFoundation for MP4 and standalone PCM WAV. Both passed pause, seek,
resume, loop, end, close and release. With `GPUI_AV_CYCLES=250` and
`GPUI_AV_CHECK_HEAP=1`, all 750 entities expired. The shutdown heap
check found no AVPlayer or AVPlayerItem after two seconds.

**Physical observations.** The tester watched the built-in Liquid Retina
XDR display and listened to quiet playback. The selected output checked
during the restarted sequence was AirPods Pro over Bluetooth at 48 kHz.
The tester confirmed all seven pairs looked and sounded aligned
in each of the four visible runs, including after the pauses following
cue three. They confirmed dialogue matched the actors' lips and that
the final eight-second windowless WAV was audible and stopped cleanly.
The first attempt was muted at the system level. During a later
attempt the player opened outside the visible desktop. Neither attempt
counts as a completed observation.

The [cue recipe](#picture-and-sound-cues) produced the same MP4 hash as
E67. For listening, FFmpeg copied the video and re-encoded the AAC with
`volume=0.22`. The [captured onsets](../experiments/e68-macos-playback/cues.csv)
use the same ScreenCaptureKit thresholds as the previous day. Captured
picture followed the audio blocks by 181–193 ms continuously and
173–200 ms with pause before the hour. After the hour, the rebuilt
consumer repeated both tests on the same Bluetooth route. Picture
followed by 172–195 ms continuously and 177–194 ms with pause.
These timestamps do not establish when sound reaches a Bluetooth
listener. The human observations are qualitative.

The speech check played about 29 seconds starting at 03:43 of
[Tears of Steel](https://mango.blender.org/about/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), from the
[720p source](https://download.blender.org/demo/movies/ToS/tears_of_steel_720p.mov)
listed in `scripts/fetch-real-clips.sh`. The local copy retained the
credit scroll, copied the H.264 video and normalized and transcoded
audio to quiet 48 kHz AAC. The standalone listening clip used eight
seconds of this dialogue converted to 44.1 kHz mono PCM. The transport
tests used the Big Buck Bunny files described above. No media ships
with the package.

**Sustained rendering before the counter correction.** [E68](../experiments/e68-macos-playback/README.md)
records a separate muted 3,615 s run in a nonfocused GPUI window on
a temporary 60 Hz virtual display. A single 1080p60 H.264/AAC timeline
played without seeks. Mean CPU was 33.87% of one core, peak physical
footprint 318.19 MiB, and all 722 process samples had eight descriptors.
No 250 ms presentation stall was detected. Maximum frame-to-player
clock drift was 19.40 ms. The backend presented 212,797 frames and
skipped 4,081 (1.88%). The hour establishes sustained rendering under
these conditions. It cannot establish uninterrupted physical viewing,
audible continuity for an hour or a sub-1% skip rate.

**Counter correction and retest.** At the original revision the sample
cursor started 33.33 ms ahead of the player timestamp in the H.264
fixture. The first two lost frames went uncounted. The correction in
`f4555f149c97da8b06768df7cdd852d91a3c6d73` uses the track's mapping
between player and media time. In two isolated 60 s traces the old
counter saw 3/5 and 42/44 skips. The revised counter agreed with the
returned pixel buffer timestamps for 55/55 and 136/136 skips in two
new runs. The workloads differed, so compare each count to the trace
from its own run. The change does not alter frame scheduling.

Both packaged transport checks passed after the rebuild. One
windowless lifecycle run then failed at startup with AVFoundation
`-11800` and Core Audio `!dev` (560227702). The system audio log
recorded an I/O start failure and two default output changes within
half a second. The windowless path does not execute the frame counter.
The timing suggests a route transition, but causality and recovery
remain unverified. No device setting was changed to reproduce it.

A fresh 250-cycle retry with heap inspection passed on the corrected
build. All 750 entities expired and no native players or items remained
after shutdown. Both the initial successful run and this retry used the
same packaged lifecycle command.

In the [matched short runs](../experiments/e68-macos-playback/README.md#matched-short-runs),
the corrected builds reported 0.31% and 0.37% skipped, 18.75 and
23.84 ms maximum drift, and seeks below 200 ms. Both corrected and
original builds exceeded the 300 ms startup target in this comparison.
The corrected runs used more CPU here. One original run reached
100 ms drift. Keep sustained frame delivery, startup variation, CPU
cost and concurrent playback open. The hour predates the statistics
fix and was not repeated.

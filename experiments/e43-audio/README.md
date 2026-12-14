# E43 — How much does audio cost when both players deliver the soundtrack?

Earlier runs compared muted GStreamer fallback with mpv null output.
Run both audio-only routes unmuted on the same private sound server.
Verify that it receives the expected music. The monitor reads only
the test sink. No microphone or system desktop audio is recorded.

## Setup

Linux, Debian 13, Intel Xeon Platinum 8573C, four-core quota, 16 GiB,
Xvfb at 1×, no physical GPU or sound card. Rust 1.100.1, stock GPUI
0.3.16 without a window, GStreamer 1.26.2, mpv 0.40.0, PulseAudio 17.0,
FFmpeg 7.1.5, Python 3.12, NumPy 2.3.5, psutil 7.2.2. Both audio-only
processes open the same SHA-256 checked *Big Buck Bunny* 640×360
H.264/AAC excerpt © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Do not run the unmuted lab directly on a desktop unless you intend
to hear it. The driver starts a private user-mode PulseAudio server
without loading normal startup scripts. Only its Unix socket and one
virtual 48 kHz stereo output are loaded. Use a host without physical
devices for a controlled test, as automatic sink selection could
otherwise pick a different route. The probe rejects missing streams.

Install the tools separately, including GStreamer's PulseAudio plugin.
Use the same [E13](../e13-reference/) environment. If the PulseAudio
modules are in a custom location, set PA_MODULE_PATH and the dynamic
loader path accordingly. This host used Debian packages extracted
into a temporary directory. No system sound service was changed.

```sh
bash scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
cargo build --release --locked -p gpui-av-lab --example backend
python3 -m unittest discover experiments/e43-audio
python3 experiments/e43-audio/measure.py target/release/examples/backend > /tmp/audio.jsonl
python3 experiments/e43-audio/summary.py /tmp/audio.jsonl
```

## Measurement boundaries

Four pairs in AB, BA, AB, BA order. Each fresh process warms up for
three seconds, plays for ten, pauses for two, then seeks to four
seconds. CPU is percent of one core. RSS in MiB near the end of playback.
The second sampler checks for a single active unmuted stream owned by
a child of the test runner, reads process CPU times at four and twelve
seconds from launch and adds the player and server costs within each
trial. The capture process runs separately. Monitoring contributes
work to the server, so these are instrumented costs. The short window
has 0.125 percentage-point granularity at 100 Hz. The main ten-second
measurements use E13's normal per-player accounting.

A temporary PCM monitor captures signed 16-bit, 48 kHz stereo. FFmpeg
decodes the first twelve seconds once as a reference. Average the two
channels and use normalized cross-correlation to locate one second
of audio starting at four and nine seconds. Search one second before
to two seconds after the expected offset. Require a score of at least
0.9 for both windows. Report the change in offset between windows.
The offsets depend on startup timing and buffering. This checks
content and relative timing across five seconds. It cannot establish
speaker latency, channel separation, gapless playback or A/V sync.
No recordings are stored in the project.

## [Results](pairs.jsonl)

Medians with the original polling policy and the new audio-output mode.
Each player sent float32 stereo at 22,050 Hz. All eight runs matched.
The weakest match was 0.9981. The offset changed by zero samples in
every run. GPUI submitted and replaced zero video frames.

| Metric | mpv | gpui-av |
| --- | ---: | ---: |
| Player CPU, ten seconds | 2.85% | 1.46% |
| Player RSS | 47.21 | 50.73 |
| Player CPU, eight seconds | 2.94% | 1.37% |
| Service CPU, eight seconds | 1.69% | 0.94% |
| Player + service CPU, eight seconds | 4.62% | 2.31% |
| Separate capture CPU | 0.50% | 0.44% |
| Paused player CPU | 0.00% | 0.16% |
| Seek event, ms | 13.61 | 4.48 |
| Startup event, ms | 233.51 | 131.39 |

gpui-av used less player and combined CPU in every pair, with more
resident memory. A zero may reflect counter resolution. Startup and
seek boundaries differ. mpv includes launch to playback restart,
gpui-av measures entity creation to Playing. Seek waits for restart
vs the backend's completion event. See E13 before interpreting those
times. GPUI retained 50.90 MiB 500 ms after release.

## Credits and licenses

This independent monitor uses Lennart Poettering, Pierre Ossman and
the PulseAudio contributors' [null sink](https://gitlab.freedesktop.org/pulseaudio/pulseaudio/-/blob/v17.0/src/modules/module-null-sink.c)
and [pacat/parec](https://gitlab.freedesktop.org/pulseaudio/pulseaudio/-/blob/v17.0/src/utils/pacat.c).
Debian 17.0+dfsg1-2+b1 lists LGPL-2.1-or-later for the main package.
The [GStreamer PulseAudio plugin](https://gstreamer.freedesktop.org/documentation/pulseaudio/pulsesink.html)
credits Lennart Poettering and reports LGPL. The soundtrack reference
uses the FFmpeg contributors' [command-line decoder](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/fftools/ffmpeg_dec.c),
Debian GPL-enabled build. Correlation uses the NumPy developers'
[FFT module](https://github.com/numpy/numpy/blob/v2.3.5/numpy/fft/_pocketfft.py)
under [BSD-3-Clause](https://github.com/numpy/numpy/blob/v2.3.5/LICENSE.txt).
See [E13](../e13-reference/#attribution-and-verification) for mpv,
its JSON IPC and psutil. All tools are installed separately.
No external source or media bundled.

## Can a local audio session sleep until a bus message?

Compare the old 250 ms safety deadline with pure bus notifications
after local audio has loaded. GStreamer sends end-of-stream, seek,
state and error messages. Audio-only local files have no caption sink,
video end flag or network header checks to poll. Keep existing
deadlines for videos, streams and during loading. If the Linux bus
watch is unavailable or fails, the 20 ms polling fallback remains.
This change extends [E11's notifications](../e11-backend/notifications/)
using the GStreamer contributors' [GstBus poll descriptor](https://gstreamer.freedesktop.org/documentation/gstreamer/gstbus.html#gst_bus_get_pollfd)
(LGPL-2.0-or-later). No change to the system audio server or decoder.

Rebuild the old backend with the new lab. In a temporary source copy
of this revision, replace only the two GStreamer files with the
pre-change versions from 5b5a72c. Use a separate build directory, or
ensure Cargo recompiles both changes. The active benchmark used
the same new audio-output mode in both binaries. The subsequent
probe startup handling affects only `--probe-audio`. The lab reads
main-thread voluntary context switches from /proc/thread-self/status
during the same two-second idle interval, including the wait itself.

```sh
out=$(mktemp -d)
cp -r crates lab Cargo.toml Cargo.lock rust-toolchain.toml "$out"
for file in crates/gpui-av-gstreamer/src/{pipeline,session}.rs; do
  git show "5b5a72c:$file" > "$out/$file"
done
CARGO_TARGET_DIR="$out/old" cargo build --release --locked --manifest-path "$out/Cargo.toml" -p gpui-av-lab --example backend
cargo build --release --locked -p gpui-av-lab --example backend
python3 experiments/e43-audio/measure.py "$out/old/release/examples/backend" \
  --candidate target/release/examples/backend > "$out/pair.jsonl"
python3 experiments/e43-audio/summary.py "$out/pair.jsonl"
# Recheck the pooled recorded trials from the repository.
python3 experiments/e43-audio/summary.py experiments/e43-audio/{notifications,repeat}.jsonl
GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4" cargo test --locked \
  -p gpui-av-gstreamer --lib -- --ignored --test-threads=1 \
  audio_loops_and_ends bus_wakes_a_paused_seek paused_file_bursts
```

The initial attempt reused the same executable through a shared Cargo
target directory. Retain those [identical-binary controls](control.jsonl)
separately. The driver now rejects matching SHA-256 values. In that
attempt both sides recorded nine voluntary switches in every trial,
yet the two median RSS values differed by 1.27 MiB. The executable
paths and file backing differed. Do not infer a memory improvement
from a similar difference in the [first valid run](notifications.jsonl).
The [repeat](repeat.jsonl) uses copies of both binaries with matching
basenames in adjacent directories. The old and new SHA-256 values were
`b83682b4910050a0d68b4745a2f91b21cc19a1a1e45fb7c645eafcad9fbe17ab`
and `dea535a2a601668789de7f7564b922d586c087caf802daa6fd27e35bc37d7094`.

| Local audio, eight pairs | Original | Notifications |
| --- | ---: | ---: |
| Paused CPU | 0.187% | 0.061% |
| Voluntary context switches, total over 16 s | 70 | 8 |
| Active CPU | 1.74% | 1.74% |
| Active RSS | 51.91 | 51.29 |
| Time to Playing, ms | 178.96 | 132.20 |
| Seek event, ms | 3.74 | 4.12 |
| Released RSS | 52.09 | 51.47 |

The repeat alone measured 0.230% vs 0.087% paused CPU and 51.97 vs
51.87 MiB RSS. Paused switches fell from eight or nine to one every
time. Adopt the change for the idle saving. Active CPU was flat.
Do not claim a memory or startup win given the control and build
differences. Both series matched the soundtrack at both points with
zero change in offset, no video submissions and no replacements.
With the GPUI test clock frozen, real-file playback reached Playing,
completed a paused seek, looped, and ended after looping was disabled.

## Final reference run

[Four fresh pairs](final.jsonl) on fcfdb2a repeated the mpv comparison
with notifications enabled. All matches exceeded 0.98 and the offset
changed by zero samples over five seconds. Neither player presented
video. CPU includes the monitor's overhead in the service, while the
recorder's own process is counted separately.

| Metric | mpv | gpui-av |
| --- | ---: | ---: |
| Player CPU, ten seconds | 2.65% | 1.58% |
| Player RSS | 47.10 | 50.60 |
| Player + service CPU, eight seconds | 4.12% | 2.19% |
| Separate capture CPU | 0.31% | 0.38% |
| Paused player CPU | 0.00% | 0.08% |
| Seek event, ms | 16.02 | 4.89 |
| Startup event, ms | 167.38 | 117.18 |

The player used less CPU but more RSS in this comparison. These are
two different players with different buffering and event boundaries.
The paired backend experiment above isolates the timer change.
The E27 alternate-track tests still passed their state assertions but
emitted GStreamer critical diagnostics on a mixed-rate switch. This
single-track benchmark does not verify audio transitions.

# E40 — Can we collect native playback evidence on hosted desktops?

Test AVFoundation on macOS and Media Foundation on Windows against mpv
without losing the audio measurements when the display is unavailable.
The four independent attempts use [E13](../e13-reference/) unchanged.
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

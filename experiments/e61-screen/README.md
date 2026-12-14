# E61 · Does the software renderer put the film on screen?

Can stock GPUI's OpenGL fallback reduce the CPU cost of Mesa software
Vulkan while keeping the full player visible? A submission count alone
cannot answer this. On our ordinary Xvfb display the GL process reported
238 submissions and two drops while the screen stayed black. Mesa
reported failure to attach X11 shared memory. Exclude those timings.

## Screen check

On a dedicated 1× display, run `check.py` outside the timed trials.
It verifies the original MP4 digest using [E35](../e35-accounting/),
captures the only 800×530 window using [E38](../e38-occlusion/) and
ignores the moving controls. Compare 80×45 block averages of the picture
against the first 288 frames from system FFmpeg. Three samples starting
five seconds after launch, about 1.2 seconds apart, must match at mean
absolute RGB error ≤6 on the 0–255 scale and advance by 12–48 frames.
Reject matches in the opening two seconds, which include black frames.
These loose bounds detect a broken display path on this specific film.
They cannot certify every frame, HDR, precise cadence or physical display.

| Xvfb MIT-SHM | Renderer | Nearest reference indices | Largest mean error |
|---|---|---|---:|
| Enabled | Vulkan | 109, 139, 169 | 2.77 |
| Enabled | GL | Rejected, black frame 2 | — |
| Disabled | Vulkan | 112, 142, 172 | 2.75 |
| Disabled | GL | 111, 141, 171 | 2.76 |

## Paired results

Use a second dedicated Xvfb with MIT-SHM disabled **for both**. This
changes display transport, so compare only within the series. Debian 13,
Xeon Platinum 8573C, four-core quota, 16 GiB, Mesa 25.0.7, GStreamer
1.26.2, stock GPUI 0.3.16, Rust 1.100.1, source 22f75d7. One unmodified
binary. The GL wrapper excludes Vulkan only in its child. Confirmed
lavapipe was mapped only on the Vulkan side. No GPU, overlay or speakers.

[E43](../e43-audio/) audio monitor and [E45](../e45-sampling/) packet
audit, identical 640×360 H.264/AAC clip, controls visible, three seconds
warmup, ten seconds active, two paused, twenty paused seeks per trial.
[Four pairs](paired.jsonl) in ABBA ABBA order. Medians except counts.

| Measure | Vulkan | GL |
|---|---:|---:|
| CPU % of one core | 37.07 | 50.25 |
| Resident MiB | 167.87 | 164.59 |
| First picture ms | 465 | 344 |
| Paused CPU % | 0.50 | 0.76 |
| Seek p95 ms | 47.78 | 56.18 |
| Maximum clock difference ms | 37.35 | 39.00 |
| Resident MiB 500 ms after release | 163.14 | 162.57 |
| Submitted / dropped | 953 / 7 | 955 / 5 |
| Inexact seeks | 0 / 80 | 0 / 80 |

GL reduced RSS and startup time in all four pairs but used more CPU
in every pair. Keep adapter selection with GPUI. Require a separate
screen check when comparing renderer changes.

## Reproduce on Linux

Use E43's audio setup, ImageMagick, xwininfo, an unused display number
and a VK_DRIVER_FILES pointing at lavapipe. To reproduce the negative
control, omit `-extension MIT-SHM` and run just the screen checks.
The attachment failure may be specific to this host.

```bash
set -eu
bash scripts/fetch-real-clips.sh --sample
export DISPLAY=:98 GSETTINGS_BACKEND=memory GPUI_AV_MEMORY=1
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp -extension MIT-SHM &
server=$!
trap 'kill "$server"' EXIT
cargo build --release --locked -p gpui-av-lab --example pacing
d=$(mktemp -d)
cp target/release/examples/pacing "$d/"
cat > "$d/gl" <<'SH'
#!/bin/sh
export VK_DRIVER_FILES=/dev/null
exec "$(dirname "$0")/pacing" "$@"
SH
chmod +x "$d/gl"
e=experiments/e61-screen
python3 -m unittest discover -s "$e"
python3 "$e/check.py" "$d/pacing"
python3 "$e/check.py" "$d/gl"
GPUI_AV_GSTREAMER_STATS=1 python3 experiments/e43-audio/measure.py "$d/pacing" --video --candidate "$d/gl" > "$d/paired.jsonl"
python3 experiments/e45-sampling/audit.py "$d/paired.jsonl"
```

## Credits

Zed Industries and GPUI contributors provide [adapter selection](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_context.rs)
(Apache-2.0). Thanks to Mesa contributors for
[LLVMpipe](https://docs.mesa3d.org/drivers/llvmpipe.html) and
[lavapipe](https://gitlab.freedesktop.org/mesa/mesa/-/tree/mesa-25.0.7/src/gallium/frontends/lavapipe)
(MIT with file-specific terms in Debian's Mesa copyright notices).
See [E43](../e43-audio/#credits-and-licenses) for the audio tools.
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). The check
uses installed FFmpeg and ImageMagick. No external code or media bundled.

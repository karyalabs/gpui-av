# What does the shared transport cost?

Compare the original text controls with an icon transport using the
same player and backend. Keep the timeline separate from the picture,
put the play target between five-second jumps, group sound on the left
and keep track selection, repeat and fullscreen on the right. Compact
layouts can wrap when a file has both extra audio and captions.
Show elapsed and remaining time while scrubbing. Audio has no video
canvas. Keep names available as tooltips and accessibility labels.

The icons are original paths embedded in the crate. GPUI rasterizes
them into cached masks. No asset source, font installation, network
request, startup registration or extra dependency is required. The
shared controls are optional. Using a backend or building custom
controls does not create them.

## Setup

Same verified *Big Buck Bunny* excerpt (© Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)) and
[paired measurement procedure](../e11-backend/README.md). Linux,
Xeon Platinum 8573C, four-core quota, 16 GiB, stock GPUI 0.3.16,
GStreamer 1.26.2, Xvfb and software Vulkan. No overlay or GPUI
patch. Same 800×530 window, 800×450 picture and full controls.
Run the pacing comparison with `--controls` against the build from
PR #70. Four fresh processes per version, ten seconds each after
three seconds of warmup. CPU percent of one core, end-of-sample
process RSS. No physical display or audio output.

## Measurements

[Masks](masks.jsonl) compare the first icon prototype with the text
transport. Median CPU moved from 36.55% to 36.68%. Including Xvfb,
39.50% to 39.43%. RSS went from 187.64 to 193.95 MiB. Cadence was
23.85 to 23.95 fps with one median drop per ten seconds in both.
This is a design change with a measurable memory cost on this machine.
A host using the backend alone does not render this bar.

[Image alternative](images.jsonl) used the same drawings as 48 px
SVG image sources with one cached Arc per icon and state. The median
changed from 37.15% to 34.88% CPU, 187.44 to 195.14 MiB and 23.90 to
23.95 fps. Drops changed from 12 to six across 40 seconds (median
1 to 0.5 per ten seconds). One candidate run accounted for five drops.
Separate series have different baseline performance. The image path
failed to recover memory. Keep the simpler GPUI SVG masks with native
scale handling and no application-level image cache.

These prototype runs preceded the final fixed-width clocks, volume
tooltip and accessibility toggle state. The resize test exercises the
same rail before and during scrubbing at 320, 480 and 800 px. Also
checked video and audio visually on Xvfb, including a narrow video with
two audio tracks and subtitles. Screen reader output and rendering on
a hardware GPU still need verification. The design keeps secondary
controls grouped on the right, with wrapping instead of a hidden menu.
See [the spec](../../docs/spec.md) for design research and credit to
Alexey Novikov and 2dubs LLC's MIT-licensed Plays. No assets or code
were reused.

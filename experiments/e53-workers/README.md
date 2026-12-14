# E53 — Which stage benefits from a worker limit?

[E52](../e52-mkv/) reduced decoder and color conversion workers together.
The smaller working set came with some extra reported drops. Isolate the
stages before selecting a policy for the experimental low-memory profile.

Use the same host, stream-copy verification, stock GPUI, timing and sound
monitor as E52. No overlay, physical GPU or audio device. Rebuild all
four variants from 92d0af6. In temporary source copies disable only the
conversion limit or only the decoder limit. Check that the binaries
are distinct. Auto is the existing default. Decoder sets only the
avdec_h264 worker count to one. Convert sets only videoconvert to one.
Both sets both limits. No pixel format, buffer depth or clock changes.

Use four blocks of four fresh processes per workload. Each configuration
runs once in each ordinal position. Each ordered pair of different
configurations appears once as neighbors within the blocks. Report
medians except frame totals. Compute paired differences inside each
block. Preserve all attempts and exclude whole blocks with unexplained
packet intervals from matched comparisons. A small sample can identify
a consistent memory effect without resolving a small CPU difference.

## Reproduction

From the project root in E52's Linux environment, with its verified clip
and prerequisites installed, run the following commands. The build
script needs Bash and GNU sed.

```bash
set -eu
# Fetch the experimental commit if the local clone only has squashed main.
git cat-file -e 92d0af6^{commit} 2>/dev/null || git fetch origin refs/pull/118/head
e=experiments/e53-workers
d=$(bash "$e/build.sh")
ffmpeg -v error -i 'clips/real/Big Buck Bunny.mp4' -map 0:v:0 -map 0:a:0 \
  -c copy -avoid_negative_ts disabled "$d/sample.mkv"
export GSETTINGS_BACKEND=memory GPUI_AV_GSTREAMER_STATS=1
for mode in backend video; do
  python3 "$e/study.py" "$d/sample.mkv" "$d" "$mode" > "$d/$mode.jsonl"
done
python3 "$e/summarize.py" "$d/sample.mkv" "$d"
```

The [E52 attribution](../e52-mkv/#attribution) covers gpui-av's own
scheduling policy (MIT), the GStreamer contributors'
[libav worker setting](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-libav/ext/libav/gstavviddec.c)
(LGPL-2.0-or-later), the Matroska specification and FFmpeg tools.
See [E43](../e43-audio/#credits-and-licenses) for the sound monitor.
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No external source or media incorporated.

## Windowless backend

[All sixteen runs](backend.jsonl), four complete blocks. Muted video
without controls. CPU in percent of one core and memory in MiB.

| Metric | Auto | Decoder | Convert | Both |
| --- | ---: | ---: | ---: | ---: |
| CPU % | 7.73 | 6.18 | 5.78 | 6.47 |
| RSS | 74.15 | 65.96 | 74.20 | 65.79 |
| Paused CPU % | 0.173 | 0.144 | 0.204 | 0.144 |
| Playing ms | 222.82 | 168.28 | 171.10 | 193.72 |
| Seek ms | 23.03 | 32.37 | 36.88 | 32.56 |
| Released RSS | 75.99 | 68.09 | 75.88 | 68.08 |
| Unmounted replacements | 960 | 960 | 959 | 950 |
| Reported drops | 0 | 0 | 1 | 10 |

The two decoder limits saved memory in every block. The median
paired change was −8.15 MiB for decoder alone, +0.04 MiB for conversion
alone and −8.38 MiB for both. Each candidate reduced CPU in three of
four blocks. All had a higher median paused seek time than automatic.

## Visible playback

[All sixteen runs](video.jsonl) with stock controls and monitored
audio passed the packet audit. Each mode supplied 960 intervals.
All 320 paused seeks were exact. The largest soundtrack offset change
was one sample, on Convert. These are software-renderer observations.

| Metric | Auto | Decoder | Convert | Both |
| --- | ---: | ---: | ---: | ---: |
| CPU % | 38.49 | 39.91 | 39.37 | 37.13 |
| RSS MiB | 175.42 | 167.41 | 174.46 | 167.21 |
| First picture ms | 402 | 457 | 506 | 429 |
| Paused CPU % | 0.476 | 0.544 | 0.518 | 0.573 |
| Seek p95 ms | 58.41 | 73.46 | 48.65 | 60.75 |
| Peak picture clock difference ms | 30.41 | 80.65 | 60.08 | 71.31 |
| Released RSS MiB | 166.94 | 162.74 | 166.46 | 162.63 |
| Submitted | 957 | 957 | 948 | 951 |
| Reported drops | 3 | 3 | 12 | 9 |

Both had the lowest visible CPU median but used more CPU than Auto
in three matched blocks. Decoder also used more in three blocks.
All limits worsened median first picture and peak picture clock
difference. Four runs per mode do not establish a sustained CPU win.

## Decision

Keep automatic workers by default. Use Decoder for eligible MKV files
in the experimental low-memory profile. It saved 7.99 MiB in the median
visible block versus 8.20 MiB for Both while matching Auto's submission
and drop totals. It also matched Auto's windowless frame counts. Preserve
MP4 behavior. Recheck sync, seek tails and playback on low-core devices
before considering wider use. The main 30.x% CPU target remains open.

The final `gpui-av-player/gstreamer-low-memory` release build passed
the [same pixel check](pixels.txt) as E52. All six candidate images
matched expected channels. To repeat after building the four variants,
run the following from the repository root.

```bash
CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 \
cargo build --release --locked -p gpui-av-lab --example pacing \
  --features gpui-av-player/gstreamer-low-memory
python3 experiments/e52-mkv/pixels.py "$d/sample.mkv" "$d/auto/pacing" target/release/examples/pacing
```

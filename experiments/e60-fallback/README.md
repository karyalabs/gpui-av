# E60 · Which backend played the clip?

The first VP9/Opus clip timed out in a Windows tier B fallback run. Could
the label identify the failing decoder? The lab used the backend immediately
after open for both the verdict and report. A child can still refuse through
the event queue. The original row cannot establish which backend timed out.

## Reproduce

Run `cargo test -p gpui-av-lab asynchronous_refusal`. An asynchronous
refusal followed by successful test-pattern playback previously spent
15.21 s waiting for a failure and reported the refusing child. With the fix,
both cases passed in 0.26 s. This measures the test, not decoder speed.
The lab now applies the manifest exception at startup, records the last
observed child and separates requested backends in the coverage table.
Timeout phases distinguish startup, expected failure and seek.

After the ordinary Windows tier B run, use the same binary and generated
clip with `python experiments/e60-fallback/probe.py target/release/gpui-av-lab.exe`.
The first process opens it twice with a private registry. A fresh process
reuses the path. Check whether the file exists before interpreting a cache
hit. Each trial keeps its own JSON row even if another fails. The deadline
and ordinary corpus order are unchanged. Loader time overlaps application
startup. Do not add it to time to first frame.

## Linux smoke test

Debian 13, Xeon Platinum 8573C, four-core quota, Xvfb, Mesa software
rendering, GStreamer 1.26.2, release opt-level 2, 64 codegen units.
One muted lab trial per condition. CPU is percent of one core across
open through seek, RSS is sampled at the end, frames cover playback only.

| Open | Loader ms | First picture ms | Seek ms | CPU % | RSS MiB | Shown / dropped |
|---|---:|---:|---:|---:|---:|---:|
| First | 1181.79 | 661.79 | 95.52 | 98.34 | 147.7 | 108 / 1 |
| Retry | shared | 60.80 | 89.09 | 93.12 | 149.6 | 107 / 1 |
| Reopen | 27.75 | 117.79 | 190.75 | 96.14 | 145.6 | 106 / 2 |

All three played and sought. This transcode checks the diagnostic only.
Keep Windows causality and the original MP4 performance target open.

```sh
d=$(mktemp -d)
ffmpeg -i "clips/real/Big Buck Bunny.mp4" -t 5 -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -row-mt 1 -b:v 2M -c:a libopus -b:a 96k "$d/bunny.webm"
echo '{"clips":[{"file":"bunny.webm","audio_codec":"opus","video_codec":"vp9","width":640,"height":360,"duration":5,"expect":"plays"}]}' > "$d/one.json"
python3 experiments/e60-fallback/probe.py target/release/gpui-av-lab --backend gstreamer --manifest "$d/one.json" --clip bunny.webm --clips "$d" --out "$d"
```

[Big Buck Bunny](https://www.bigbuckbunny.org/), © 2008 Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), five-second
excerpt transcoded with system FFmpeg. Registry isolation uses the
[GStreamer contributors' registry implementation](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.26.2/subprojects/gstreamer/gst/gstregistry.c)
(LGPL-2.0-or-later). No media, third-party code or codecs included.

# E62 · Defer the plugin scan for occasional playback

How much work can an app avoid when it installs the platform chain but
never uses GStreamer? What does it cost when the first file needs it?

`gpui_av_platform::init_on_demand(cx)` uses the same ordered backends as
`init(cx)`. The unit value of GStreamerBackend skips the constructor's
warmup. When the chain reaches that backend, [E51](../e51-loader/) still
initializes it asynchronously, wakes waiting players and replays commands.
This neither unloads an initialized runtime nor changes explicit version
or availability queries. Existing initialization keeps preloading.

## Linux

One release build with E60 loader diagnostics. Debian 13, Xeon Platinum
8573C, four-core quota, 16 GiB, Xvfb 1280×800 at 1×, Mesa software Vulkan,
stock GPUI 0.3.16, GStreamer 1.26.2, Rust 1.100.1. For each mode run four
pairs ABBA ABBA with a fresh process and empty private registry on each
attempt. OS caches may be warm. Process CPU excludes any separate scanner
process. This stress test measures first use after a fresh install.

[Unused](unused.jsonl) measures two seconds after entering GPUI, starting
immediately before registering the backends. Preload wrote the registry
in four of four trials. On demand did so in zero. Median process CPU time
fell from **48.57 to 2.92 ms**, RSS growth from **6.47 to 0.07 MiB**.
This is a once-per-process cost.

[Audio only](audio.jsonl) runs without a window. [Video](lifecycle.jsonl)
uses an 800×530 player with controls. Both use the same SHA-256 checked
640×360 24 fps H.264/AAC MP4 and muted output. Three seconds warmup,
ten active and two paused. Twenty paused seeks per video, one per audio
run. RSS after release sampled at 500 ms. CPU is percent of one core.
Medians except counts. Playing is a state event, submission is measured
at the player, and neither measures physical output.

| Measure | Audio preload | Audio deferred | Video preload | Video deferred |
|---|---:|---:|---:|---:|
| Playing or first picture ms | 690.78 | 828.17 | 905.86 | 980.77 |
| Active CPU % | 1.123 | 1.120 | 36.20 | 37.54 |
| Active RSS MiB | 55.60 | 55.43 | 172.24 | 171.09 |
| Paused CPU % | 0.043 | 0.039 | 0.465 | 0.484 |
| Seek ms, p95 for video | 2.72 | 1.74 | 68.31 | 51.37 |
| Max drift ms | — | — | 40.51 | 43.66 |
| RSS after release MiB | 55.91 | 55.64 | 165.18 | 162.90 |
| Submitted / dropped | 0 / 0 | 0 / 0 | 955 / 5 | 959 / 2 |

All 160 video seeks reached their target. [E35](../e35-accounting/)
reconciled all 960 and 961 packet intervals respectively. The two
policies converge on the same playback implementation. Treat variation
during playback as inconclusive. Choose deferred loading for optional
playback when the idle savings justify additional first-use latency.
Keep preloading for the default. The native probe also runs the visible
comparison on Windows after installing GStreamer. Physical devices and
sustained playback under controlled load need separate tests.

## Reproduce

Use a dedicated display and Mesa defaults. Run from the repository root.

```bash
set -eu
bash scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export GSETTINGS_BACKEND=memory
cargo build --release --locked -p gpui-av-lab --example backend --example pacing
e=experiments/e62-loading
d=$(mktemp -d)
for mode in unused lifecycle audio; do
    python3 "$e/measure.py" target/release/examples "$mode" > "$d/$mode.jsonl"
done
python3 "$e/report.py" "$d"
python3 -m unittest discover -s "$e"
```

[Big Buck Bunny](https://www.bigbuckbunny.org/), © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). See
[E51 credits and licensing](../e51-loader/#credits-and-licensing)
for the GStreamer initialization and registry, GPUI task and async-channel
implementations. This option reuses the existing gpui-av loader.
No external implementation, codecs or media included.

## Warm registry with monitored audio

Use the same build for both labels. Repeat with the ordinary system
registry, E43 private PulseAudio monitor, E45 packet audit and all
controls. Both series use ABBA ABBA order. Reverse the meaning of A
and B in the second series. Run outside other benchmarks. Eight paired
trials from a326e98 passed the packet, seek and sound audits. Keep all
runs, including a 70.71% CPU session.

| Median or count | Preload | On demand |
|---|---:|---:|
| CPU % | 33.38 | 33.88 |
| RSS MiB | 166.68 | 166.94 |
| First picture ms | 394.64 | 440.11 |
| Paused CPU % | 0.524 | 0.407 |
| Seek p95 ms | 54.41 | 53.99 |
| Max drift ms | 39.29 | 65.76 |
| RSS after release MiB | 162.49 | 162.10 |
| Submitted / dropped | 1912 / 8 | 1873 / 47 |

All 320 seeks were exact. Losses increased from 7 to 34 in the
[first series](warm.jsonl) and 1 to 13 in the [reversed series](reversed.jsonl).
Two on-demand sessions accounted for 39 losses, including 13 replacements
and 26 upstream or sink losses. The same loader completes before the
measurement interval in both cases. The data cannot isolate the cause
of the stalls. Keep preloading for frequent video use. No visible CPU,
memory or frame-delivery win established. A [repeat of the unused
probe](unused-repeat.jsonl) with fresh registries measured 49.51 vs
4.91 ms CPU time and 6.44 vs 0.07 MiB RSS growth.

```bash
# Use the build, variables and directory from the Linux run above.
cp target/release/examples/pacing "$d/"
cat > "$d/later" <<'SH'
#!/bin/sh
export GPUI_AV_PROBE_LOADING=on-demand
exec "$(dirname "$0")/pacing" "$@"
SH
chmod +x "$d/later"
export GPUI_AV_PROBE_LOADING=preload GPUI_AV_GSTREAMER_STATS=1 GPUI_AV_MEMORY=1
python3 experiments/e43-audio/measure.py "$d/pacing" --video --candidate "$d/later" > "$d/warm.jsonl"
python3 experiments/e43-audio/measure.py "$d/later" --video --candidate "$d/pacing" > "$d/reversed.jsonl"
python3 "$e/warm.py" "$d"
```

## Hosted Windows with GStreamer installed

[Windows runner](https://github.com/karyalabs/gpui-av/actions/runs/49262934884/job/151561257823),
a326e98, same verified MP4, release profile, muted controls, one empty
registry per process and the same loader diagnostics. Reproduce after
installing GStreamer using the native probe workflow or run
`python experiments/e62-loading/measure.py target/release/examples lifecycle`.
Check the [eight native trials](windows.jsonl) with `python experiments/e62-loading/windows.py`. All stayed on Media Foundation. All four
preload processes completed the scan and created their registry.
All four deferred processes avoided it.

| Median or count | Preload | On demand |
|---|---:|---:|
| CPU % | 44.80 | 47.95 |
| RSS MiB | 87.09 | 82.75 |
| First picture ms | 2294 | 2264 |
| Paused CPU % | 0.00 | 0.39 |
| Seek p95 ms | 62.45 | 59.07 |
| RSS after release MiB | 85.24 | 78.17 |
| Submitted / dropped | 961 / 0 | 961 / 0 |
| Exact seeks | 80 / 80 | 80 / 80 |

RSS was lower in every pair. The player did not report drift here.
Reported submissions can include the interval boundary. Do not infer
physical sync, hardware decode or a CPU win from this comparison.

### Independent reference checks

The same job ran [E40](../e40-native/) before installing GStreamer.
On this hosted Windows desktop, Media Foundation video measured
47.02% CPU, 83.70 MiB and 240 submissions with zero reported drops.
mpv 0.41.0 gpu-next with software decode and null audio used 375.16%
and 127.68 MiB with 33 frame drops. The two player counters cover
different stages. Each player ran once. These results cannot rank them.

Windows native audio-only reported OutputUnavailable and mpv WASAPI
timed out. With GStreamer installed the fallback reached Playing after
7.78 s and used 1.56% CPU and 55.47 MiB. mpv null audio used 0.16%
and 95.76 MiB. A null sink does not establish audible playback.

On the [macOS runner](https://github.com/karyalabs/gpui-av/actions/runs/49262934884/job/151561257274),
AVFoundation audio used 1.45% and 43.56 MiB vs mpv 0.42.0 null audio
at 0.88% and 137.39 MiB. mpv video closed its IPC connection.
The first AVFoundation video sample took 17.80 s, including 7.76 s
waiting for the foreground after the timer. Of four timing repeats,
one unguarded repeat took 11.83 s including 1.80 s foreground wait.
Three valid samples used 14.92–16.07% and 66.36–71.95 MiB. Keep the
two overruns visible and exclude them from that range. Two guarded
successes are insufficient to establish a scheduling fix. This job
did not test on-demand loading on macOS.

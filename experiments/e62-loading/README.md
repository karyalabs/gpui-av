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
comparison on Windows after installing GStreamer. Physical devices,
native-only residency and persistent warm registries need separate tests.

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

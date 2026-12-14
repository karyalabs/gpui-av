# E50 — Does late conversion help with the current stock renderer?

[E14](../e14-planar/) moved color conversion to the point where the
player needs a picture. [E41](../e41-combined/) combined that with a
shorter upstream queue. Since then [E47](../e47-frame-move/) removed a
shared pixel clone. Isolate late conversion against the updated default
with the normal queue, sound and stock GPUI. Use the same decoder, size
and clock. Test what the sink received, since a planar build can fall
back to BGRA.

The ordinary sink receives 921,600 bytes of BGRA for each 640×360
picture and the player copies those into an owned image. The candidate
receives 345,600 bytes of I420 and converts directly into the image
allocation. While unmounted the candidate can omit conversion. Both
visible routes upload a full BGRA image. The copy timer includes color
conversion only on the candidate, so use process totals for decisions.
Both are CPU paths.

## Reproduce

Linux Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb
1280×800 at 1×, Mesa lavapipe, Rust 1.100.1, GStreamer 1.26.2, stock
GPUI 0.3.16. Both release binaries built from ee5dcd7 before the
branch switch. See [E43](../e43-audio/) for the private PulseAudio
server and [E44](../e44-sound/) for the visible playback protocol.
Install xwininfo and ImageMagick for the dedicated display. Use the
same SHA-256 verified 640×360 H.264/AAC source. No overlay, physical
GPU, speaker or HDR screen.

```bash
set -euo pipefail
bash scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export CARGO_TARGET_DIR="$PWD/target"
d=$(mktemp -d)
mkdir "$d"/{app,stock,planar,overlap}
git archive 8546319 crates lab Cargo.toml Cargo.lock rust-toolchain.toml | tar -xC "$d/app"
for mode in stock planar; do
  features=()
  if [ "$mode" = planar ]; then
    features=(-p gpui-av-gstreamer --features gpui-av-gstreamer/planar)
  fi
  cargo build --locked --release --manifest-path "$d/app/Cargo.toml" -p gpui-av-lab \
    "${features[@]}" --example pacing --example backend
  cp target/release/examples/{pacing,backend} "$d/$mode/"
done
backend() {
  python3 experiments/e11-backend/compare.py "$d/stock/backend" "$d/planar/backend"
}
# The original first pass coincided with test builds. Record separately.
backend > "$d/overlap/backend.jsonl"
for n in paired repeat; do
  GPUI_AV_GSTREAMER_STATS=1 python3 experiments/e43-audio/measure.py "$d/stock/pacing" \
    --video --candidate "$d/planar/pacing" >"$d/$n.jsonl" 2>"$d/$n.err"
  grep -E 'negotiated appsink-|frames copied at' "$d/$n.err" > "$d/$n.txt"
done
backend > "$d/backend.jsonl"
GPUI_AV_GSTREAMER_STATS=1 python3 experiments/e38-occlusion/pixels.py \
  "$d/stock/pacing" "$d/planar/pacing" > "$d/display.txt" 2>"$d/display.err"
grep -E 'negotiated appsink-|frames copied at' "$d/display.err" > "$d/display-routes.txt"
python3 -m unittest discover experiments/e50-planes
python3 experiments/e50-planes/report.py "$d"
```

Each series runs ABBA twice with fresh processes, three seconds to
warm up, ten active and two paused. The visible test starts from the
three-second scene with live controls, verified sound and an 800×450
picture in an 800×530 window. The windowless backend uses the E11
muted route and no view. Each process does one paused seek without
a window or twenty with controls. CPU is percent of one core excluding
Xvfb. RSS in MiB near the end of playback and again 500 ms after
release. Medians except totals. The Linux host has variable load.
Compare only inside each series.

## Attribution

Credit Daniel Bohan Zhu's [gpui-media planes](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/planes.rs)
for delaying conversion (Apache-2.0 option) and Mohamed A.'s
[Alhazen output negotiation](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/src/output.rs)
for retaining a packed fallback (Apache-2.0, Copyright 2026 Mohamed A.).
See [E9](../e9-renderer/) and [E14](../e14-planar/#credit-and-licensing)
for the license checks, GStreamer implementation and LGPL notices,
and [E43](../e43-audio/#credits-and-licenses) for the sound monitor.
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No external renderer code, codecs or media bundled.

## Visible results

[First four pairs](paired.jsonl), [repeat](repeat.jsonl), and the
[initial](paired.txt) and [repeat](repeat.txt) negotiation and timing
logs. E45 accepted all eight pairs. The first visible process started
after the PR repair tests finished. Keep its 13 reported drops and
57.70% CPU. Each column compares stock → planar.

| Metric | Initial | Repeat | All eight |
| --- | ---: | ---: | ---: |
| Active CPU % | 43.36 → 34.92 | 35.08 → 35.87 | 36.95 → 35.52 |
| Active RSS MiB | 167.30 → 165.51 | 167.38 → 165.13 | 167.38 → 165.46 |
| Copy ms | 0.445 → 0.570 | 0.265 → 0.390 | 0.280 → 0.410 |
| Paint ms | 0.310 → 0.170 | 0.170 → 0.155 | 0.180 → 0.160 |
| First picture ms | 445 → 591 | 426 → 392 | 426 → 434 |
| Paused CPU % | 0.60 → 0.71 | 0.58 → 0.62 | 0.59 → 0.64 |
| Seek p95 ms | 89.78 → 72.76 | 64.73 → 65.17 | 70.50 → 69.76 |
| Peak picture clock difference ms | 70.73 → 60.97 | 76.21 → 31.25 | 76.21 → 33.56 |
| Released RSS MiB | 162.82 → 162.82 | 162.43 → 162.67 | 162.79 → 162.76 |
| Submitted / intervals | 940/959 → 955/959 | 951/959 → 956/960 | 1891/1918 → 1911/1919 |
| Reported drops | 19 → 4 | 8 → 4 | 27 → 8 |

RSS fell in seven pairs by a paired median of 2.14 MiB. CPU fell in
all four initial pairs but only one repeat pair. The median paired
change was −3.55 CPU points. Neither group had a run under 31%.
All 320 paused seeks returned the requested timestamp. No unexplained
packet intervals. Soundtrack offsets varied by at most one sample over
five seconds. These checks do not measure scanout or speaker latency.
Copy and paint times are medians of whole-session averages including
seeks and startup. The stock copy timer excludes upstream conversion.

## Windowless results

The [first attempt](overlap/backend.jsonl) coincided with workspace
compilation and tests. It measured 9.65% → 9.90% CPU, 66.28 → 64.70
MiB RSS and 4 → 18 reported drops. Keep it separate. Repeat with the
same saved binaries after those jobs and visible trials finished.

| [Clean rerun](backend.jsonl), four pairs | Default | Planar |
| --- | ---: | ---: |
| CPU % | 4.57 | 3.45 |
| Active RSS MiB | 66.28 | 64.56 |
| Playing ms | 167.71 | 161.31 |
| Paused CPU % | 0.123 | 0.167 |
| Seek ms | 29.13 | 31.00 |
| Released RSS MiB | 68.32 | 66.22 |
| Unmounted replacements | 960 | 960 |
| Reported drops | 0 | 0 |

CPU, active RSS and released RSS fell in every pair. Median paired
changes were −1.03 CPU points, −1.58 MiB active and −2.10 MiB
released. Paused CPU rose in every pair. No image copies or video
submissions in either group. The backend test does not measure
display cadence or sync.

## Display checks and decision

[E38 display checks](display.txt) found zero changed RGB channels at
four seconds in open, partially covered and clipped views with and
without the caption. The existing script calls its second binary
`painter`. Here that label means the planar build using stock GPUI.
[Negotiation logs](display-routes.txt) show BGRA in all three stock
processes and I420 in all three candidates. A separate E29 check on
the captioned MKV remux matched in both builds, but both used BGRA.
That comparison covers fallback only.

Expose `gstreamer-planar` independently on the platform and player
crates. Keep it optional. It avoids shortening the decoded queue for
apps that want to try the memory savings. Cargo unifies features across
dependents, so a separate request for `gstreamer-low-memory` still
activates the shorter queue. No feature changes for default callers.
The preparation command uses 8546319, the same tree as ee5dcd7.

```sh
python3 experiments/e50-planes/features.py
cargo check --locked -p gpui-av-platform --no-default-features --features gstreamer-planar
cargo test --workspace --locked --features gpui-av-player/gstreamer-planar
cargo check --locked -p gpui-av-player --features gstreamer-low-memory
```

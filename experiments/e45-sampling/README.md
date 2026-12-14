# E45 — Can opaque video skip both shader work and blending?

[E19](../e19-opaque/) proved a dedicated image opaque at upload and
skipped destination blending. [E24](../e24-simple/) reduced the fragment
shader to one sample while keeping the blend. Test a single additional
pipeline that does both, with the [E25](../e25-atlas/) compact first
glyph and icon pages to offset pipeline memory. Compare the combined
cost against stock. This trial cannot isolate individual contributions.

Use E19's complete alpha reduction on every dedicated color image.
Reuse the answer only for the same texture generation. Require every
sprite in the batch to have unit opacity, no grayscale and no rounded
corners. Keep GPUI's ordinary path for premultiplied windows. The
specialized pipeline retains the vertex clipping, texture coordinates,
filtering, depth and scene order. Pixel changes or extra lost frames
disqualify the candidate. This remains a CPU upload with another read
of the source pixels, about 21 MiB/s at 640×360 and 24 fps.

## Reproduce

Base 0989fe5 with the updated opacity fixture. Same [E44](../e44-sound/)
Debian 13 host, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb
1280×800 at 1×, Mesa lavapipe software Vulkan, Rust 1.100.1, GStreamer
1.26.2, GPUI 0.3.16 and wgpu 30.0.2. Both use live controls at 800×530,
an 800×450 picture, normal image presentation and default GStreamer
settings. No overlay, hardware GPU, physical sound card or HDR screen.
Use E43's private PulseAudio monitor with FFmpeg and a dedicated Xvfb
display. Install ImageMagick and xwininfo for the fixture checks.

```sh
set -eu
bash scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export CARGO_TARGET_DIR="$PWD/target"
d=$(mktemp -d)
mkdir "$d/app"
cp -r lab crates Cargo.lock Cargo.toml rust-toolchain.toml "$d/app/"
python3 experiments/e45-sampling/prepare.py "$d/renderer"
cargo build --locked --release --offline -p gpui-av-lab --example pacing --example opacity
cp "$CARGO_TARGET_DIR/release/examples/pacing" "$d/stock"
cp "$CARGO_TARGET_DIR/release/examples/opacity" "$d/fixture"
cargo build --release --offline --config "$d/renderer/gpui-av.toml" \
  --manifest-path "$d/app/Cargo.toml" -p gpui-av-lab --example pacing --example opacity
b="$CARGO_TARGET_DIR/release/examples"
python3 experiments/e33-interpolation/check.py "$d/fixture" "$b/opacity" --pattern
python3 experiments/e37-painter/layers.py "$d/fixture" "$b/opacity"
python3 experiments/e45-sampling/check.py "$d/fixture" "$b/opacity"
python3 experiments/e43-audio/measure.py "$d/stock" --video --candidate "$b/pacing" > "$d/paired.jsonl"
python3 experiments/e44-sound/report.py "$d/paired.jsonl"
```

Same verified [Big Buck Bunny](https://www.bigbuckbunny.org/) excerpt
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Use the E44 protocol. Alternate fresh processes in ABBA order twice,
align the sampling start at three seconds in the film, measure ten
seconds of playback, pause for two seconds and run twenty paused seeks.
Check E35 packet intervals and E43 soundtrack matches. CPU is percent
of one core across the process, excluding Xvfb. RSS in MiB at the end
of playback and 500 ms after release. Report group medians except totals.

## Attribution

The experiment adapts Zed Industries' GPUI [texture atlas](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_atlas.rs),
[batch selection](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_renderer.rs)
and [sprite shaders](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/shaders.wgsl).
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE), confirmed in the pinned
gpui-pre-wgpu 0.3.16 manifest. The helper retains the original license
and each modified source file carries a change notice. The changes
apply to a private copy of the checksum-verified release only.

Credit to Daniel Bohan Zhu's [gpui-media scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for the in-scene rendering direction ([Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml)).
See [E9](../e9-renderer/) for the independent architecture reviews and
[E43](../e43-audio/#credits-and-licenses) for the monitor, reference
decoder, analysis tools and licensing. No media or binaries bundled.

## Pixel and timing checks

[Eight RGB comparisons](pixels.txt) matched byte for byte on Xvfb.
The E33 scaled source was 512 pixels wide and GPUI uses a dedicated
texture only above 512 in at least one dimension. The new fixture
scales a 640×80 pattern to 800×100, clipped in the same window.
Test the dedicated opaque row in color, grayscale and behind an
overlapping panel as well as the original transparency, rounding and
shared texture cases. These tests check visual output. They cannot
establish the cost of a production host with large font repertoires.

The [initial series](initial.jsonl) exposed a timing validation bug.
The last stock trial started at 3,083,333,333 ns, exactly two frames
late after truncation to integer nanoseconds. Its 244 intervals had
240 submissions and one reported drop. Three intervals remain
unexplained. The original E44 check allowed this value by one
nanosecond. Tighten the exclusive upper bound and add a regression
case. All original E44 trials still pass.

[Audit](audit.py) the checked-in series with the verified clip in
place. Exclude both sides when either trial fails the E44 check or
has a nonzero packet residual. Retain reported drops. The first
three pairs used 37.47% → 31.98% CPU and 169.01 → 160.73 MiB RSS.
Submissions fell from 718 to 717 of 720. Including all four pairs
for diagnosis gives 35.50% → 31.45% CPU and 168.79 → 160.32 MiB,
with three reported drops on each side. Treat the repeat separately.

```sh
python3 experiments/e45-sampling/audit.py
python3 -m unittest discover experiments/e44-sound
python3 -m unittest discover experiments/e45-sampling
```

## [Repeat](repeat.jsonl) and decision

| Metric | Repeat stock → patch | Seven matched pairs stock → patch |
| --- | ---: | ---: |
| CPU | 30.05% → 29.00% | 33.53% → 30.22% |
| Active RSS | 167.66 → 160.95 | 168.57 → 160.77 |
| Paused CPU | 0.49% → 0.38% | 0.40% → 0.40% |
| First picture, ms | 360 → 329 | 418 → 331 |
| Seek p95, ms | 54.61 → 55.57 | 57.25 → 55.04 |
| Peak picture clock difference, ms | 25.59 → 35.19 | 37.35 → 38.24 |
| Released RSS | 163.23 → 158.62 | 163.27 → 158.50 |
| Submissions | 941 → 953 of 960 | 1659 → 1670 of 1680 |
| Reported losses | 19 → 7 | 21 → 10 |

The repeat includes one stock outlier at 65.27% CPU with 18 losses.
The other three pairs in that repeat had one stock loss and four
patched losses combined. The patched 27.33% run lost three pictures.
Keep these rows. All 280 matched paused seeks were exact. Soundtrack
matches exceeded 0.998 and offsets changed by at most two samples over
five seconds. These observations cannot verify physical A/V sync.

Median within-pair change was −1.60 CPU percentage points (lower in
six of seven pairs) and −7.73 MiB RSS (lower in all seven). First
picture improved in only three pairs despite the group medians.
Keep the change experimental. It missed the continuous CPU and
delivery targets. Retest atlas sizing independently in a populated
host and measure GPU memory and opacity scan overhead at 1080p and 4K
before considering an upstream proposal.

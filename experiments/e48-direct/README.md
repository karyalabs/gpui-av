# E48 — Can GPUI skip the pending upload copy?

[E47](../e47-frame-move/) removed one pixel clone in gpui-av. GPUI's
wgpu atlas still stores owned bytes until the next flush. When the
source is already BGRA the atlas copies the entire borrowed slice to
do so. The queue then copies those bytes into staging memory.

Test an [isolated patch](direct.patch) that writes straight to the
queue for a dedicated BGRA image with the exact full texture byte
count. GPUI 0.3.16 dedicates a texture when either dimension exceeds
512. Keep packed images, glyphs, swizzled formats and missing textures
on the original path. Share the queue write code with the normal flush.
Unlike [E10](../e10-texture-reuse/) there is no texture reuse here.
Texture allocation, sampling, blending and the scene stay the same.
The queue still stages the frame. The decoder still supplies CPU data.

Immediate staging moves work into paint_image. Comparing this timer
alone would omit the old flush. Compare full process costs and delivery.
A discarded image can no longer cancel a queued write before flush.
Investigate abandoned writes, pressure between submits, device loss and
multiple windows on hardware before considering an upstream change.

## Reproduction

Use the [E47 host and build settings](../e47-frame-move/#reproduction)
and [E44 controlled playback](../e44-sound/) with ImageMagick and
xwininfo. Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB,
Xvfb 1280×800 at 1×, Mesa lavapipe software Vulkan, Rust 1.100.1,
GStreamer 1.26.2, GPUI 0.3.16 and wgpu 30.0.2. Both players include
E47. Both present a 640×360 H.264/AAC source at 800×450 in an 800×530
window with live controls, a private PulseAudio monitor and no overlay.
No physical GPU, sound card or HDR display.

```bash
set -euo pipefail
bash scripts/fetch-real-clips.sh --sample
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
d=$(mktemp -d)
e=experiments/e48-direct
b="$CARGO_TARGET_DIR/release/examples"
mkdir "$d/app"
git archive e2b50dc lab crates Cargo.lock Cargo.toml rust-toolchain.toml | tar -xC "$d/app"
build() {
  cargo build --release --manifest-path "$d/app/Cargo.toml" \
    -p gpui-av-lab --example pacing --example opacity "$@"
}
build --locked
cp "$b/pacing" "$d/stock"
cp "$b/opacity" "$d/fixture"
python3 "$e/prepare.py" "$d/renderer"
build --offline --config "$d/renderer/gpui-av.toml"
python3 experiments/e45-sampling/check.py "$d/fixture" "$b/opacity"
for trial in paired repeat; do
  GPUI_AV_GSTREAMER_STATS=1 python3 experiments/e43-audio/measure.py "$d/stock" \
    --video --candidate "$b/pacing" > "$d/$trial.jsonl" 2>"$d/$trial.log"
  grep 'frames copied at' "$d/$trial.log" > "$d/$trial.txt"
done
python3 "$e/report.py" "$d"
python3 "$e/prepare.py" "$d/trace" --trace
build --offline --config "$d/trace/gpui-av.toml"
"$b/pacing" 'clips/real/Big Buck Bunny.mp4' --controls 2>"$d/trace.log"
"$b/opacity" 2>"$d/fixture.log"
for name in trace fixture; do
  echo "$name"
  grep '^E48 ' "$d/$name.log" | sort | uniq -c
done
```

## Attribution

Modifies Zed Industries' [GPUI atlas](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_atlas.rs).
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). The helper retains the
license from the checksum-verified release and marks the modified
source. Uses the wgpu contributors' [Queue::write_texture](https://docs.rs/wgpu/30.0.2/wgpu/struct.Queue.html#method.write_texture),
MIT OR Apache-2.0. Checked both locked package manifests.

Credit Daniel Bohan Zhu's [gpui-media scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for in-scene presentation ([Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml)).
See [E9](../e9-renderer/) for the other architecture studies.
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
[E43 credits](../e43-audio/#credits-and-licenses) cover the analysis
and monitoring tools. No media or binaries bundled.

## Results and decision

[Initial](paired.jsonl) and [repeat](repeat.jsonl) each used two ABBA
cycles. Each fresh process warmed up to the three-second scene, played
ten seconds, paused for two and sought twenty times. All eight pairs
passed E45's checks. CPU is percent of one core excluding Xvfb, RSS
in MiB at the end of playback and 500 ms after releasing the session.
[Initial](paired.txt) and [repeat](repeat.txt) copy and paint statistics
cover the entire session including startup and seeking. Medians except
totals. Each column shows stock → immediate.

| Metric | Initial | Repeat | All pairs |
| --- | ---: | ---: | ---: |
| CPU % | 34.08 → 33.64 | 32.08 → 32.92 | 32.08 → 33.42 |
| Active RSS | 165.17 → 165.65 | 165.39 → 165.99 | 165.17 → 165.79 |
| Copy ms | 0.280 → 0.255 | 0.205 → 0.245 | 0.250 → 0.245 |
| Paint ms | 0.215 → 0.300 | 0.200 → 0.230 | 0.200 → 0.285 |
| First picture ms | 442 → 408 | 417 → 409 | 421 → 409 |
| Paused CPU % | 0.57 → 0.64 | 0.54 → 0.51 | 0.54 → 0.62 |
| Seek p95 ms | 64.65 → 76.63 | 59.54 → 75.19 | 60.68 → 76.63 |
| Peak picture clock difference ms | 37.36 → 42.17 | 40.85 → 58.88 | 37.36 → 52.17 |
| Released RSS | 160.71 → 160.09 | 161.12 → 159.95 | 160.94 → 160.01 |
| Submissions | 953 → 954 | 950 → 954 | 1903 → 1908 |
| Reported drops | 7 → 6 | 10 → 6 | 17 → 12 |

Both routes accounted for 1920 packet intervals. All 320 paused seek
pictures had exact timestamps. Soundtrack offset varied by at most
one sample over five seconds. These checks cannot verify scanout or
physical sync. The three [RGB checks](pixels.txt) matched for scaled
patterns, grayscale and overlapping layers.

Keep the deferred GPUI upload. Immediate staging used less CPU in two
pairs, less active RSS in three and less released RSS in seven.
Median paired changes were +1.44 CPU points, +0.48 MiB active and
−0.85 MiB released. P95 seek time rose in six pairs. The smaller
number of reported losses does not outweigh the CPU, active memory
and seek costs. Do not extrapolate to a discrete GPU.

A separate [trace](traces.txt) recorded 302 direct 640×360 writes in
the muted control run. The small UI uploads still used the fallback.
The opacity fixture took both paths, five direct 640×80 and one packed
320×40. Trace logging was disabled for every performance comparison.

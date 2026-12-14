# E42 — Does the optional GPUI patch help the low-memory backend?

Pair [E41](../e41-combined/) with the [E25 combined GPUI renderer](../e25-atlas/).
Both processes enable the same GStreamer late conversion and shorter queue.
Only the second build uses a smaller first glyph and icon atlas plus the
[E24 plain sprite pipeline](../e24-simple/). Check the whole player.
The patches change the host renderer, so the results cannot establish a
per-session saving for a host that already has populated atlases.

## Method

Debian 13, Intel Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb
1280×800 at 1×, Mesa lavapipe software Vulkan, GStreamer 1.26.2, Rust
1.100.1, GPUI 0.3.16. Source 2fe2261. Same verified 640×360 H.264/AAC
[Big Buck Bunny](https://www.bigbuckbunny.org/) excerpt © Blender
Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Muted, fallback audio. No X11 overlay, physical GPU, sound card or HDR
display. Live controls, 800×530 window, 800×450 picture.

Run in a temporary copy so the path override stays out of Cargo.lock
in the original project. Point CARGO_TARGET_DIR at an absolute build
directory. The measurements used a warm cache.

```sh
set -eu
bash scripts/fetch-real-clips.sh --sample
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
out=$(mktemp -d)
cp -r lab crates Cargo.lock Cargo.toml rust-toolchain.toml "$out/"
python3 scripts/prepare-gpui.py "$out/renderer" --variant combined
(
  cd "$out"
  cargo build --release --locked -p gpui-av-lab -p gpui-av-platform \
    --features gpui-av-platform/gstreamer-low-memory --example pacing
  cp "$CARGO_TARGET_DIR/release/examples/pacing" stock
  cargo --config renderer/gpui-av.toml build --release -p gpui-av-lab \
    -p gpui-av-platform --features gpui-av-platform/gstreamer-low-memory --example pacing
)
mkdir "$out/repeat"
for dest in "$out" "$out/repeat"; do
  python3 experiments/e35-accounting/compare.py "$out/stock" \
    target/release/examples/pacing > "$dest/player.jsonl"
done
```

Use [summary.py](summary.py) from the root with the sample present
to verify the [first](player.jsonl) and [second](repeat/player.jsonl)
recorded series. Before means stock renderer. After means combined.
Eight pairs in total with a fresh process each time. Warm up three
seconds from first picture, play ten, pause for two, then seek 20
times and release. CPU is relative to one core, excluding Xvfb. RSS
in MiB at the end of active playback and 500 ms after releasing the
player. Report medians except totals for frames. Count the deliberate
800 ms stalls separately. See [E35](../e35-accounting/) for the packet
audit and its limits. A submission is not proof of scanout.

## Results

| Visible, eight pairs | Stock renderer | Combined patch |
| --- | ---: | ---: |
| Active CPU | 31.48% | 31.13% |
| Active RSS | 167.82 | 160.26 |
| Submitted / packet intervals | 1,917 / 1,919 | 1,909 / 1,922 |
| Reported losses | 2 | 12 |
| Unexplained intervals | 0 | 1 |
| Maximum sampled clock offset per run, ms | 30.52 | 33.69 |
| First picture, ms | 437.73 | 499.34 |
| Paused CPU | 0.56% | 0.55% |
| Paused seek p95 per run, ms | 51.22 | 53.68 |
| Released RSS | 160.90 | 156.13 |

RSS fell in every pair with a median paired saving of 7.53 MiB.
CPU fell in four pairs and rose by 0.41 points in the median pair.
The first four pairs accounted for 11 of the 12 reported patched
losses. One more interval was unexplained. Keep the signed residual.
Both builds submitted all 160 seek pictures at their exact targets.
The four separate stalls per build yielded 861 submissions and 99
reported drops over 960 packet intervals each.

Keep stock GPUI. The memory improvement merits further investigation
of mask sizing on its own. The combined patch has insufficient evidence
of CPU savings and worse delivery in this test. Even the stock renderer
with E41 exceeded the CPU target here. Do not treat the previous 29.59%
result as sustained. Compare only paired trials within each experiment.

## Credit

The [E24 shader and batch patch](../e24-simple/#attribution) and
[E25 mask patch](../e25-atlas/#attribution) modify GPUI's
[renderer, shaders and atlas](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/).
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). The preparation script
keeps the upstream license and both patches include change notices.
Credit Daniel Bohan Zhu's [gpui-media](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for in-scene presentation (Apache-2.0 option) and Mohamed A.'s
[Alhazen](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/src/output.rs)
for format selection (Apache-2.0). See [E41](../e41-combined/#credits)
for the GStreamer implementation and notices. No new third-party code.

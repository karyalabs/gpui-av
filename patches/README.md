# Optional GPUI renderer experiments

**Most apps should stay on stock GPUI.** These experiments target
`gpui-pre-wgpu` 0.3.16, tested on Linux with software Vulkan. The Mac
Metal renderer and Windows Direct3D renderer use different paths.
The patches leave decoding and audio output alone. They do not enable
HDR or hardware acceleration.

Choose one `--variant` per directory. The helper defaults to `reuse`
for existing scripts. The library always builds with stock GPUI unless
the host chooses an override.

| Variant | Change | Tradeoff |
| --- | --- | --- |
| [compact](../experiments/e25-atlas/) | Start small text and icon atlases at 256×256 | Savings shrink when a larger host fills the first page |
| [simple](../experiments/e24-simple/) | Specialize rendering for plain rectangular images | Extra pipeline memory |
| [combined](../experiments/e25-atlas/) | Apply compact and simple together | Test font coverage and playback in your own host |
| [painter](../experiments/e37-painter/) | Draw quads in scene order without a depth buffer | Can shade hidden content in overlapping windows and panels |
| [reuse](../experiments/e10-texture-reuse/) | Keep one compatible video texture for reuse | Extra memory while paused, mixed CPU and frame results |

The painter variant affects every window. In [E38](../experiments/e38-occlusion/)
it saved memory in all twelve pairs but used more CPU in all four
trials behind an opaque panel. Keep stock GPUI for overlapping panels.
If testing painter, include captions and the actual host's clipping.

## Try it locally

From the gpui-av repository, use Python 3.12+ and Git. Pick a new
destination outside the Cargo registry. No global Cargo config is edited.

```sh
python3 scripts/prepare-gpui.py --variant compact target/video-renderer
cargo --config target/video-renderer/gpui-av.toml run --release \
  -p gpui-av-player --example player -- "clips/real/Big Buck Bunny.mp4"
```

Fetch the clip first with `scripts/fetch-real-clips.sh --sample` or supply
your own path. The helper checks Cargo's cache before downloading the
exact release from crates.io. Use `--offline` to prohibit downloads. The
generated config uses an absolute path. Keep it local. The helper refuses
to overwrite an existing directory, so reuse the config on later runs.

For a separate GPUI app, run the same helper from the app root using its
path in your checkout of gpui-av, then pass the generated config to
`cargo run` or `cargo build`. Verify with
`cargo --config target/video-renderer/gpui-av.toml tree -i gpui-pre-wgpu`.
The first line should show the local path. A dependency cannot enable
a Cargo patch on the application's behalf. The override applies to the
whole application, including other images. Do not combine it with an
existing override for the same renderer.

Cargo records the selected source in the application's Cargo.lock.
To go back to the registry build, omit `--config` and build once without
`--locked`. Review the lockfile before committing. No fork, feature flag,
registry edit or environment variable is needed. The production workspace
does not include a patch section.

## Keeping a patch enabled in a host workspace

The generated config uses Cargo's [`[patch.crates-io]`](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html#the-patch-section).
For a persistent override, prepare the same crate in a stable location
such as `vendor/gpui-pre-wgpu` under the **host workspace root**.
Add this to that root's `Cargo.toml` and omit `--config`.

```toml
[patch.crates-io]
gpui-pre-wgpu = { path = "vendor/gpui-pre-wgpu" }
```

If the table exists, add just the package line. Ensure the directory is
available on every build machine before Cargo runs. Keep the license and
notices with vendored source and omit the machine-specific `gpui-av.toml`.
Run `cargo tree -i gpui-pre-wgpu` to verify the path, review the lockfile
change and check a clean build with `--locked`. This applies to the
crates.io renderer. A host using a Git dependency needs an override
matching its actual source and version.

## Texture reuse details

The wgpu atlas allocates dedicated textures for images wider or taller
than 512 pixels. When one such image is removed while a same-size
replacement is pending, retain one allocation up to 8 MiB per atlas.
Its original key disappears immediately. An exact match gets a fresh
view, ID generation and full upload on the same queue. The queue stages
the bytes directly on reuse, saving a temporary Rust allocation for
BGRA. An incompatible size or format always takes the normal path.

The spare is released with its live replacement or on atlas reset.
Storage is bounded even when the host switches between several movies.
An idle paused player can hold a spare. This tradeoff matters for chat
apps. The experiment does not change clipping, geometry, the player
API or the renderer's GPU selection. It never creates an X11 overlay.

## Maintenance and attribution

The [patch](gpui-pre-wgpu-0.3.16.patch) modifies the published
[gpui-pre-wgpu 0.3.16 atlas](https://docs.rs/crate/gpui-pre-wgpu/0.3.16/source/src/wgpu_atlas.rs),
a snapshot of [Zed](https://github.com/zed-industries/zed/tree/344bcda/crates/gpui_wgpu).
Copyright 2022 - 2025 Zed Industries, Inc. The original
[Apache 2.0 license and notice](LICENSE-APACHE) are included here and
retained in the generated crate. Changes by gpui-av contributors are
marked in the file. Keep these notices when redistributing the patch.

Credit to Daniel Bohan Zhu's [gpui-media scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for the idea of keeping video in the ordinary image scene. The
[manifest](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml)
offers GPL-3.0-or-later OR AGPL-3.0-or-later OR Apache-2.0. No code
from that project was incorporated. The allocation strategy follows
our [E9 measurements and design credits](../experiments/e9-renderer/).

Before updating, check for equivalent upstream support. If still needed,
review the new source, license and Cargo.lock checksum, regenerate the
diff against the exact archive and run `scripts/test-renderer.sh` and the playback checks.
Never apply it blindly to a different release. The standard install
should keep working independently.

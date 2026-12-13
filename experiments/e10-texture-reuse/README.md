# E10 — optional texture reuse in the full player

## Question

Can the full GPUI player reuse a dedicated wgpu texture and avoid a
temporary copy while preserving the scene, frame delivery and stock
installation? The [opt-in patch](../../patches/README.md) is a local
change to the published renderer. No player calls a patched API.

## Setup

Debian 13 on a Xeon Platinum 8573C, four-core quota, 16 GiB limit,
Mesa software Vulkan (lavapipe), Xvfb, no hardware GPU or audio device.
Rust 1.100.1, gpui-pre 0.3.16, wgpu 30.0.2, GStreamer 1.26.2.
Benchmarked the full PlayerView from 16ac5b6. The only dependency
override for the candidate is gpui-pre-wgpu 0.3.16. Same verified
640×360 H.264/AAC clip from *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Both builds use live controls, muted playback, 800×530 windows and the
normal GPUI image path with an 800×450 picture. No native overlay.

Each series runs AB, BA, AB, BA with a fresh process, three seconds of
warmup and ten seconds of sampling per run. The reuse prototype retained
GPUI's temporary upload vector. The direct variant also lets wgpu stage
a reused texture from the supplied bytes. This is still a CPU upload.
The repeat uses the same direct and stock binaries.

## Results

Medians. CPU relative to one core, resident process memory at the end,
distinct frames submitted per second and reported drops per ten seconds.
The last column adds Xvfb CPU before taking medians. Each link contains
all runs. Compare within a series because host performance varied.

| Series | Build | CPU % | RSS MiB | fps | Drops | CPU with Xvfb % |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [reuse](reuse.jsonl) | before | 35.53 | 187.60 | 23.95 | 0.5 | 38.03 |
| [reuse](reuse.jsonl) | after | 35.67 | 189.45 | 23.95 | 0.5 | 38.11 |
| [direct](direct.jsonl) | before | 51.77 | 188.35 | 22.85 | 7 | 55.67 |
| [direct](direct.jsonl) | after | 39.77 | 188.13 | 23.85 | 1.5 | 42.37 |
| [repeat](repeat.jsonl) | before | 42.24 | 187.96 | 23.95 | 0 | 45.83 |
| [repeat](repeat.jsonl) | after | 40.35 | 189.74 | 23.75 | 2.5 | 44.00 |

Across both direct series (eight processes per build), the median went
from 42.24% to 40.09% CPU, 188.35 to 188.87 MiB RSS, 23.88 to 23.85 fps
and 1 to 1.5 reported drops per ten seconds. Total drops over 80 seconds
were 32 before and 17 after, heavily influenced by two slow runs.
The repeat alone had more median drops with the patch. Neither frame
parity nor a consistent CPU or memory win is established. Keep stock
GPUI as the default. Revisit on a physical GPU before promoting this
experiment. The 30% CPU target remains open.

Two stock runs in the first direct series reached 74.60% and 61.80%
CPU, with 12 and 16 reported drops. These runs are included above.
The second comparison was scheduled because of that variation. Do not
attribute the difference between the first two direct medians to the
patch. GPU performance, display scanout and physical audio cannot be
assessed here.

## Verification

In a separate diagnostic build, logging the dedicated image allocations
in `push_texture` showed 2 new and 278 reused 640×360 textures over 280
draws. That verifies allocation behavior only. The diagnostic ran outside
the timed comparison. On BGRA this also skips a temporary 921,600-byte
vector for each recycled frame. Resident memory can still increase while
paused because a spare remains with the live image. In a separate test
the stock and patched release players paused and sought to the same
timeline point (41 seconds). Xvfb screenshots matched exactly.

## Reproduce

From this checkout use a free X display, fresh directories and an idle
machine. The patch helper and the archived source use the same release.
Only Cargo's candidate lockfile changes. The first reuse-only prototype
is historical. The instructions reproduce the distributed direct version.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
work=$(mktemp -d)
git archive 16ac5b6 | tar -x -C "$work"
python3 scripts/prepare-gpui.py "$work/renderer"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
(
  cd "$work"
  cargo build --target-dir target --release --locked -p gpui-av-lab --example pacing
  cp target/release/examples/pacing stock
  cargo --config renderer/gpui-av.toml build --target-dir target --release -p gpui-av-lab --example pacing
  cp target/release/examples/pacing candidate
)
export DISPLAY=:97
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp &
server=$!
trap 'kill "$server"' EXIT
sleep 1
python3 experiments/e2-gstreamer/frame-pacing/compare.py "$work/stock" "$work/candidate" \
  --controls --x-server-pid "$server"
```

The crates.io package omits test fonts and a shader validation dependency
used by unrelated upstream tests. Run `scripts/test-renderer.sh` to compile
the actual atlas source and its tests as an isolated test target in a
temporary copy. The script uses the workspace toolchain and starts from
its lockfile. The production build needs none of this.

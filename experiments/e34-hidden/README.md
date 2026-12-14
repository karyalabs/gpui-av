# E34 — Can a hidden video release the previous picture?

## Why

[E16](../e16-clipping/) stops submitting pictures when every view is
clipped. The GStreamer sink then keeps a single sample for the next
paint. [E17](../e17-lifetime/) found that relying on automatic texture
cleanup throughout visible playback was expensive. What if we retire
only the last obsolete image of a fully unmounted player?

## Change

Both the shown image and the handle used for retiring its GPUI texture
hold strong references to the same CPU image. Release both when the
last view disappears **and** a replacement sample is queued. Check on
last unmount and on frame-ready delivery because either may come first.
GPUI can then reclaim the inactive atlas entry when processing the
window. The library does not force a redraw or promise immediate GPU
memory release. A shared atlas can have other active entries.

No queued replacement means a paused player still needs its image.
A second mounted view also keeps it. The last presented timestamp stays
available in stats even after the pixels are released. The next paint
consumes the retained sample. As before, a mapping failure counts as
a drop. A failed replacement can now leave a returning view blank
until the next usable picture. The visible path still requests
explicit retirement after uploading a new frame. No queue changes,
decoder changes, renderer patch, overlay or global settings.

## Setup

Compare `9ddd3c1` with the change, using the same
[clipping probe](../../lab/examples/clipped.rs) in both builds.
Debian 13, Intel Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb
1280×800 at 1×, software Vulkan via Mesa lavapipe, Rust 1.100.1,
GStreamer 1.26.2, stock GPUI 0.3.16. No GPU or sound card. Muted.
Use the SHA-256 checked 640×360 H.264/AAC sample of *Big Buck Bunny*,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
800×530 window with full controls and an 800×450 picture.

Four pairs per scenario, alternating AB, BA, AB, BA in fresh processes.
CPU counts all player threads, 100% per core. RSS is resident memory at
the end of playback sampling. Proportional set size (PSS) divides shared
pages among users. Measure visible PSS after three seconds of playback.
Scroll out, settle for 500 ms, then measure ten seconds of clipped
playback and take another PSS snapshot. Subtract within each process
before taking the median. Memory figures cover the whole process,
including the renderer, allocator and caches. Changes in PSS cannot
be attributed precisely to specific CPU or GPU allocations.

Pause, seek to eight seconds while hidden, expose a 32 px strip,
resume playback, then expose only the controls. Check that timestamp
reporting survives clipping, the correct new picture appears once,
and both video and the timeline restart. The separate continuously
visible comparison uses the [E13 protocol](../e13-reference/), with
three seconds of warmup after the first picture and twenty paused
seeks after each ten-second measurement.

## Results

Medians except frame totals. The [clipped series](clipped.jsonl)
records each process's visible and clipped memory separately. All four
pairs used less clipped RSS with the change. CPU rose in three pairs.
The timed interval starts after the transition, so it excludes
one-time retirement. No steady-state CPU saving is established.

| Fully clipped | Before | After |
| --- | ---: | ---: |
| RSS MiB | 170.88 | 164.92 |
| Within-process change in PSS MiB | +0.25 | −5.62 |
| Anonymous PSS change MiB | +0.26 | −2.96 |
| Shared memory PSS change MiB | −0.01 | −2.66 |
| File-backed PSS change MiB | 0.00 | 0.00 |
| Process CPU % | 7.33 | 7.92 |
| Submitted / reported dropped | 0 / 0 | 0 / 0 |
| Unmounted replacements | 960 | 961 |

Every process had zero root renders in the clipped interval. All eight
returned the eight-second picture once, with no additional drops on
return, and resumed. The [session test](../../crates/gpui-av-gstreamer/src/session.rs)
uses a weak image handle to check both orders of arrival, two mount
guards, hidden seeking and a paused guard release without a replacement.

| [Continuously visible](visible.jsonl) | Before | After |
| --- | ---: | ---: |
| Process CPU % | 43.36 | 39.74 |
| RSS MiB | 171.26 | 170.35 |
| Submitted pictures | 931 | 954 |
| Reported drops | 10 | 5 |
| Worst sampled clock offset ms | 54.31 | 56.60 |
| First picture ms | 598.53 | 548.23 |
| Paused CPU % | 0.92 | 0.60 |
| Paused seek p95 ms | 91.40 | 63.98 |
| RSS 500 ms after release MiB | 166.11 | 165.92 |

All 160 paused seeks reported the exact target timestamp. Keep the
last baseline trial in the results. Its clock advanced 10.003 seconds,
but it submitted only 218 pictures with three reported drops and
643 ms maximum drift. About 240 pictures are expected. Replacement
and sink counters do not cover every upstream loss or delay. Investigate
this discrepancy separately. The measurements cannot establish scanout
parity or speaker sync. The visible path never meets the hidden release
condition during steady playback. Do not attribute the visible CPU
difference to that release.

Keep the change for lower memory retention after scrolling away. The
full player still misses 30% CPU and zero drops. Repeat with a real
GPU, several videos sharing the same window, and rapid scroll reversals.

## Reproduce

Run on Linux with the E13 dependencies, an active display and a
writable shader cache. Use a fresh build directory for each tree.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export GPUI_AV_MEMORY=1
root=$(mktemp -d)
mkdir "$root/old"
git archive 9ddd3c1 | tar -xC "$root/old"
cp lab/examples/clipped.rs "$root/old/lab/examples/"
cargo build --locked --release --manifest-path "$root/old/Cargo.toml" \
    --target-dir "$root/before" -p gpui-av-lab --example clipped --example pacing
cargo build --locked --release --target-dir "$root/after" \
    -p gpui-av-lab --example clipped --example pacing
a="$root/before/release/examples"
b="$root/after/release/examples"
python3 experiments/e16-clipping/compare.py "$a/clipped" "$b/clipped" > "$root/clipped.jsonl"
python3 experiments/e2-gstreamer/frame-pacing/compare.py "$a/pacing" "$b/pacing" \
    --lifecycle > "$root/visible.jsonl"
python3 experiments/e34-hidden/summary.py "$root"
export GPUI_AV_CLIP="$PWD/clips/real/Big Buck Bunny.mp4"
cargo test --locked -p gpui-av-gstreamer hidden_picture_lifetime -- --ignored
```

## Credit

Credit Zed Industries, Inc., copyright 2022–2025, for GPUI's
[weak image tracking and inactive atlas cleanup](https://docs.rs/crate/gpui-pre/0.3.16/source/src/window.rs)
in `ImageAtlasCache::record_painted` and `finish_frame`. Verified
the published manifest declares Apache-2.0 and its license matches the
[retained copy](../../patches/LICENSE-APACHE). The lifecycle policy
is implemented here, with no external code copied. The in-scene design
credits Daniel Bohan Zhu's [gpui-media](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
under the [Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml).

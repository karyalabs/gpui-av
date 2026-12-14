# E26 — Audio timeline visibility

## Question

[E16](../e16-clipping/) stops picture submissions outside the content
mask. An audio message has no picture. Does the player still cause
window redraws when scrolled away? Can it keep playing, seek and resume
without running an offscreen timeline?

## Setup

Compare the player at `5202844` with a clock owned by the visible
transport element. Both use the same [probe](../../lab/examples/clipped.rs),
stock gpui-pre 0.3.16 and GStreamer 1.26.2. No overlay, rendering patches
or decoder overrides. Debian 13, Xeon Platinum 8573C, four-core quota,
16 GiB, Xvfb 1280×800 at 1×, Mesa lavapipe software Vulkan, Rust 1.100.1.
No GPU device, physical audio output or HDR display. The probe mutes
playback and checks media progress. It cannot verify audible output.

Use the same verified 640×360 H.264/AAC excerpt of *Big Buck Bunny*,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Open the file in audio-only mode with the shared controls in an 800×530
window. Warm up for three seconds. Allow 400 ms for each layout change.
Measure the following four phases within each process.

1. Display the controls for two seconds.
2. Move their top to y = 550 for ten seconds. They remain in layout.
3. Remove them from layout for two seconds while retaining the entity.
4. Remount at y = 498 for two seconds, exposing the first 32 pixels.

Require Playing and media progress within 250 ms of each interval.
Check that no pictures were submitted. Pause, seek to eight seconds,
verify the position within 250 ms and resume for a second. Count root
renders separately from video frames. CPU covers the process with 100%
equal to one core. RSS is sampled at each phase end. The process keeps
its window, decoder and caches. The shorter intervals are sanity checks.

## Results

Four alternating pairs of fresh processes per series, in AB, BA, AB, BA
order. A uses the original player, B the visible clock. Values are
per-build medians. The first [audio series](audio.jsonl) uses the
intervals above. Both versions reported zero video frames and zero
video drops in audio mode. The counters say nothing about audio glitches.

| Phase | Renders A → B | CPU % A → B | RSS MiB A → B |
| --- | ---: | ---: | ---: |
| Visible | 8 → 8 | 3.81 → 4.46 | 148.57 → 148.44 |
| Clipped | 39.5 → 0 | 4.06 → 1.41 | 149.06 → 148.85 |
| Detached | 0 → 0 | 2.53 → 1.39 | 149.70 → 149.61 |
| Partial | 8 → 8 | 3.92 → 4.90 | 149.72 → 149.63 |

The third A trial reached 16.33% clipped and 43.63% partially visible.
Keep it in the data. All four pairs used less clipped CPU with B.
The two short visible intervals had higher median CPU with B. Repeat
both visible intervals at ten seconds to check this.

### [Longer audio series](long.jsonl)

| Phase | Renders A → B | CPU % A → B | RSS MiB A → B |
| --- | ---: | ---: | ---: |
| Visible | 40 → 40 | 6.28 → 5.63 | 148.73 → 148.46 |
| Clipped | 40 → 0 | 5.62 → 1.77 | 149.21 → 148.85 |
| Detached (2 s) | 0 → 0 | 1.80 → 1.28 | 149.86 → 149.59 |
| Partial | 40 → 40 | 4.90 → 4.39 | 149.89 → 149.58 |

All eight pairs across both series showed lower clipped CPU with B.
Every ten-second visible and partial interval delivered 40 renders.
Visible CPU changed direction between series. The RSS differences were
below 0.4 MiB. Claim only the clipped redraw and CPU reduction. Detached
root renders were already zero with A because the window no longer
observed the view. The retained-handle [test](../../crates/gpui-av-player/src/tests.rs)
observes the view directly to check that its notifications also stop.

Keep the mount-owned timer. Only allocate it during playback with a
visible bar that needs independent updates. The backend keeps running.
A retained view can be scrolled back in or reattached without reopening
the source. A state change can still cause a render. This does not
detect occlusion by unrelated windows or opaque siblings.

## Video checks

One [stock](stock-video.jsonl) and one [candidate](clock-video.jsonl)
run of [E16](../e16-clipping/) each counted 240 unmounted samples, zero
submissions and zero drops during ten seconds offscreen. The process
used 4.25% and 5.94% CPU, 170.07 and 169.45 MiB RSS respectively. Both
redrew the paused seek exactly once on return with zero added drops.
Playback resumed with 23 and 20 submissions in the next second. With
only the bar visible both rendered four times per second.

### Continuous full player

The separate [pacing probe](../../lab/examples/pacing.rs) plays the
same video with the picture and all controls visible. Three seconds
of warmup precede each ten-second measurement. Same four alternating
pairs. Report median CPU, end RSS, submission rate and per-run maximum
timestamp drift. Counts are totals for four measured windows per build.

| Player | CPU % | RSS MiB | fps | Drift ms | Submitted | Dropped |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [A](before-pacing.jsonl) | 40.60 | 170.68 | 23.74 | 53.42 | 946 | 7 |
| [B](after-pacing.jsonl) | 40.31 | 170.75 | 23.95 | 43.87 | 955 | 5 |

B ranged from 34.10% to 50.88% CPU. Neither build met the 30% target
or delivered every picture in all trials. These are application
submissions and sink counters. They do not measure scanout or establish
physical A/V sync. Treat the small CPU and RSS differences as noise.

## Reproduce

Run from the checkout containing E26 with Python 3.11 or newer, the
Linux desktop dependencies and a running display server.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
root=$(mktemp -d)
for build in before after; do
    mkdir "$root/$build"
    git archive HEAD | tar -x -C "$root/$build"
    if [ "$build" = before ]; then
        for file in lib.rs tests.rs; do
            path=crates/gpui-av-player/src/$file
            git show "5202844:$path" > "$root/$build/$path"
        done
    fi
    build_examples() {
        (cd "$root/$build" && cargo build --locked --release --target-dir "$root/target-$build" -p gpui-av-lab --example clipped --example pacing)
    }
    build_examples
    cp "$root/target-$build/release/examples/clipped" "$root/$build-probe"
    sed -i 's/true, 2000/true, 10000/g' "$root/$build/lab/examples/clipped.rs"
    build_examples
    cp "$root/target-$build/release/examples/clipped" "$root/$build-long"
done
d=experiments/e26-clock
python3 "$d/compare.py" "$root/before-probe" "$root/after-probe" > "$root/audio.jsonl"
for build in before after; do
    "$root/$build-probe" "clips/real/Big Buck Bunny.mp4" --check
done
python3 "$d/compare.py" "$root/before-long" "$root/after-long" > "$root/long.jsonl"
for build in before after after before before after after before; do
    "$root/target-$build/release/examples/pacing" "clips/real/Big Buck Bunny.mp4" --controls >> "$root/$build-pacing.jsonl"
done
python3 "$d/report.py" "$root"
```

## Credit

This applies the existing gpui-av picture mount lifetime to the transport.
It uses Zed Industries' [GPUI window state APIs](https://docs.rs/crate/gpui-pre/0.3.16/source/src/window.rs)
and [view identity](https://docs.rs/crate/gpui-pre/0.3.16/source/src/view.rs),
© 2022–2025 Zed Industries, Inc.,
[Apache 2.0](https://docs.rs/crate/gpui-pre/0.3.16/source/LICENSE-APACHE).
No upstream source was copied.

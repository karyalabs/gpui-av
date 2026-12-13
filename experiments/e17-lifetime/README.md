# E17 — Can we reuse the CPU image backing a video frame?

## Question

Can an earlier release or a reusable allocation lower the cost of
continuous visible playback? Separately, how can the player report
the difference between intentionally superseded samples while hidden
and missed frames while visible?

## Competing implementations

All renderer experiments start from 4b37838. They predate the counter
change. Neither experiment changes decoder choice, source size,
controls, audio, frame pacing or GPUI's texture upload implementation.

1. **Shipped player.** Keeps a reference to the uploaded image and
   requests atlas removal after uploading the next frame. A second Arc
   shares the bytes, so removing it cannot save a whole frame by itself.
2. **[Automatic cleanup](automatic.patch).** Stock GPUI tracks weak
   references to images. Let the last CPU reference go as soon as the
   new picture replaces the old one and rely on GPUI to clear the tile.
3. **[One spare buffer](pool.patch).** Starts with automatic cleanup.
   Adds a consuming `RenderImage::into_frames` accessor to a private
   GPUI copy. When `Arc::try_unwrap` succeeds, return the previous
   frame's Vec to a single slot in the session. On the next packed BGRA
   copy, take the spare if the byte length matches. A live reader
   prevents recovery. Each new image gets a fresh ID. No aliasing,
   global pool, renderer hooks or unsafe ownership transfers. Still
   copies from GStreamer and uploads to the renderer. A paused session
   can retain a spare allocation. Measure larger files before expanding
   this approach.

## Setup

Debian 13, Xeon Platinum 8573C, four-core quota and 16 GiB, Mesa
lavapipe software Vulkan and dedicated Xvfb at 1280×800, writable
cache, GStreamer 1.26.2, Rust 1.100.1, GPUI 0.3.16. No physical GPU,
sound card or HDR screen. Muted playback with 800×530 full controls,
normal image presentation and no overlay. Same SHA-256 verified
640×360 H.264/AAC excerpt of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Each row compares four pairs in AB, BA, AB, BA order. [E13](../e13-reference/)
defines the lifecycle protocol. Three seconds warmup after first picture,
ten seconds sampled per fresh process, pause, twenty seeks and release.
CPU is percent of one core. RSS is resident memory at the end of active
playback. Drops are totals across 40 seconds per build. Other numbers
are medians. Compare within each row because load and caches varied.

## Results

| Full player comparison | CPU % | RSS MiB | fps | Drops | First picture ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Shipped → automatic](automatic.jsonl) | 38.50 → 41.79 | 170.58 → 170.41 | 23.85 → 23.70 | 5 → 10 | 400 → 511 |
| [Automatic → spare](pool.jsonl) | 39.81 → 36.58 | 171.08 → 169.54 | 23.80 → 23.95 | 6 → 3 | 354 → 658 |
| [Shipped → spare](direct.jsonl) | 34.26 → 36.02 | 170.36 → 170.84 | 23.85 → 23.85 | 11 → 5 | 436 → 557 |

Automatic cleanup alone used more CPU in every pair. The spare
experiment had stats enabled for both processes. [Lifecycle logs](copies.txt)
in run order show 1,326 buffer reuses in 1,340 copies. Median time
inside the copy call fell from 0.455 to 0.390 ms per picture, using
the rounded per-process log values. That timing includes allocation
and mapping, and excludes rendering. It is wall time, not CPU time.
The spare build also passed the paused remount and resume check.

**Decision.** Keep explicit retirement and stock GPUI. Compared
directly with the shipped player, the spare used more CPU in three of
four pairs. The first baseline run reached 61.96% CPU and accounted
for eight of its eleven drops. Lower total drops in that comparison
are weak evidence. Neither experiment justifies changing the default
or asking upstream to add an API on these numbers.

## Separating unmounted samples from drops

The released E16 clip probe reported about 250 drops at remount after
ten seconds out of view. A player that never submitted those pictures
should be able to report that separately from missing a visible frame.
GStreamer now counts distinct replaced samples as
`Stats::frames_unmounted` only when both successive samples arrived
without any mounted view. The counter is cumulative and available
before remount. Keep all transitions, sink lateness and visible
replacements under the existing accounting. Equal timestamps do not
double-count preroll. The counter is zero on backends that do not
report it. Neither this metric nor the presenter counter measures scanout.

An initial [locked prototype](locked.patch) read the pending counters
through the same mutex as the image slot. The diff applies to the two
GStreamer files at 4b37838 with the new core Stats field and lab probes.
The [clipped run](locked-clipped.jsonl) went from 6.75 to 7.49% CPU and
169.80 to 168.51 MiB RSS, with no presentations on either side.
[Visible CPU](locked-visible.jsonl) increased from 35.35 to 50.39%,
RSS changed from 169.64 to 169.32 MiB and drops rose from 3 to 22.
Two runs accounted for 20 drops. A later baseline run also exceeded
60% CPU. This host is noisy and these measurements cannot establish
the lock as the cause. We discarded that approach. A [second prototype](deferred.patch)
counted unmounted replacements immediately but still waited for paint
to publish ordinary replacements. The seventh process failed the
paused return check with one additional drop. We cannot identify the
specific frame from the log. The [six completed samples](partial.jsonl)
are excluded from comparisons.

The final build increments a separate relaxed atomic for each class
at replacement time. It also reports failed copies on either thread.
Ordinary delivery to an empty slot needs no counter update. The lab
checks for zero submissions while fully clipped, a running clock, one
picture on paused return after a seek, unchanged drop and unmounted
counts at that return, and working playback after resume.

In [four paired clipping runs](clipped.jsonl), the median count added
on paused return went from 254 to zero. Every new run counted 240
unmounted replacements in the ten measured seconds, with zero drops
and zero pictures submitted. The old return count covered a longer
interval, including settling and seeking. Comparing those two counts
directly would overstate loss. Both builds painted once on return.
Median clipped CPU changed from 5.58% to 4.93% and RSS from 169.94 to
169.57 MiB. The original run range was 4.06–11.29% CPU. Treat this as
a reporting fix, with the playback savings already measured in [E16](../e16-clipping/).

[Continuously visible controls and video](visible.jsonl) on 4b37838
and the counter change, four fresh processes per side:

| Metric | Before | After |
| --- | ---: | ---: |
| CPU % | 38.55 | 39.31 |
| RSS MiB | 170.69 | 170.66 |
| Presented fps | 23.95 | 23.95 |
| Total submissions | 958 | 954 |
| Total reported drops | 2 | 5 |
| Median of max clock drift ms | 42.66 | 42.54 |
| First picture ms | 456 | 432 |
| Paused CPU % | 0.75 | 0.55 |
| Median of p95 paused seek ms | 64.78 | 70.43 |
| Post-release RSS MiB | 165.94 | 165.98 |

Every new visible run recorded zero unmounted replacements. Four of the
five drops occurred in a single run. The median cadence held, but total
submissions fell and the CPU target remains open. These measurements
do not establish a speedup, frame parity or reduced memory use.
Clock drift measures the player's estimate at submission. Seek timing
ends at the paused picture. Post-release RSS includes the GPUI window.

Single windowless sanity runs on the new build recorded zero image
copies and draws. [Video decoding](windowless.json) used 5.62% CPU and
64.94 MiB RSS with 240 unmounted replacements. [Audio only](audio.json)
used 1.39% CPU and 52.93 MiB with zero video activity. Both clocks
advanced ten seconds. These checks exercise separate backend modes
without an active window. They cannot predict on-screen performance
or verify audible output.

## Reproduce

Run from the repo root with Python 3.12+, Git, Rust, a dedicated Linux
display, system plugins and the published GPUI crate in the Cargo cache.
Use separate target directories to avoid sharing workspace build outputs.
The preparation script checks the GPUI archive against a pinned digest from Cargo.lock and
extracts it beside the experimental app. It never edits Cargo's registry.
Provide a new directory and the PID of the dedicated X server.

```sh
scripts/fetch-real-clips.sh --sample
cargo fetch --locked
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
root=$(mktemp -d)/e17
bash experiments/e17-lifetime/prepare.sh "$root"
for tree in baseline automatic pool; do
  cargo build --offline --release --manifest-path "$root/$tree/Cargo.toml" \
    --target-dir "$root/$tree/target" -p gpui-av-lab --example pacing
done
driver=experiments/e2-gstreamer/frame-pacing/compare.py
bin=target/release/examples/pacing
compare_players() {
  python3 "$driver" "$root/$1/$bin" "$root/$2/$bin" --lifecycle --x-server-pid "$SERVER_PID"
}
unset GPUI_AV_GSTREAMER_STATS
compare_players baseline automatic
GPUI_AV_GSTREAMER_STATS=1 compare_players automatic pool
compare_players baseline pool
```

For the counter comparisons, build the baseline and current checkout
as above, adding `--example clipped --example backend` to each build.
Use the current tree's own Cargo.lock with `--locked`. In addition to
the visible driver, run the clipped comparison and both windowless
sanity checks. These commands assume the current checkout's target
directory is `target`.

```sh
bin=target/release/examples
python3 experiments/e16-clipping/compare.py "$root/baseline/$bin/clipped" "$bin/clipped"
python3 experiments/e2-gstreamer/frame-pacing/compare.py "$root/baseline/$bin/pacing" "$bin/pacing" \
  --lifecycle --x-server-pid "$SERVER_PID"
GPUI_AV_GSTREAMER_STATS=1 "$bin/backend" "clips/real/Big Buck Bunny.mp4"
GPUI_AV_GSTREAMER_STATS=1 "$bin/backend" "clips/real/Big Buck Bunny.mp4" --audio
```

## Attribution

GPUI's [image representation](https://docs.rs/crate/gpui-pre/0.3.16/source/src/assets.rs)
and [window image atlas](https://docs.rs/crate/gpui-pre/0.3.16/source/src/window.rs)
are Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). The test of automatic cleanup
follows GPUI's own last-Arc eviction test. The addition to assets.rs
is marked in the experimental diff. The helper retains the original
license and notice in the extracted crate. The standalone upstream
[RenderImage implementation](https://github.com/zed-industries/gpui/blob/b0c463b31c2548c3387f92b499a9b180a73968be/crates/gpui/src/assets.rs)
also exposes borrowed bytes. This experiment proposes a consuming
accessor for ownership transfer. The application-level spare slot was
implemented here. See [E10](../e10-texture-reuse/) for the separate
GPU texture experiment and Daniel Bohan Zhu's
[gpui-media scene integration](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
(Apache-2.0 option) for the in-scene presentation inspiration.
No plugin, codec or media file is distributed here.

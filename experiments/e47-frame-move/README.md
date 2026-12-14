# E47 — Can GPUI take an owned picture without copying it again?

Yes. The GStreamer backend first copies a borrowed mapped BGRA frame
or converts I420 into an owned buffer. The Windows backend also builds
an owned buffer and sets alpha. Both then wrapped the image with
`SmallVec::from_elem(frame, 1)`. In our pinned release even the first
inline element is cloned. Cloning an image frame copies its pixel Vec.
GPUI already accepts an array, so pass `[frame]` to RenderImage::new.
This transfers the existing pixel allocation, leaves GPUI's ownership
and retirement rules intact and also works in the lab test pattern.

The regression test checked alpha and color bytes, frame count and
allocation identity. It failed the pointer check before the change.
It passes after. SmallVec remains a transitive dependency through GPUI.
The stock renderer still uploads the result. No extra allocation pool,
unsafe code, renderer patch, overlay or change to AVFoundation surfaces.

## What the change saves

| Packed BGRA | Extra payload per frame before | At 24 fps before | Extra clone after |
| --- | ---: | ---: | ---: |
| 640×360 | 900 KiB | 21.09 MiB/s | 0 |
| 1920×1080 | 7.91 MiB | 189.84 MiB/s | 0 |
| 3840×2160 | 31.64 MiB | 759.38 MiB/s | 0 |

These are logical copy volumes, not measured bus traffic or expected
RSS reductions. One removed copy reads and writes the same number of
bytes. The [E17](../e17-lifetime/) pool experiment on 4b37838 retained
this second copy, even when the first allocation came from the pool.
Its conclusions apply to that design. Reassess reuse with the moved
frame before proposing a consuming accessor upstream.

## Reproduction

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800
at 1×, Mesa lavapipe, Rust 1.100.1, GStreamer 1.26.2, stock GPUI
0.3.16. Same SHA-256 checked 640×360 H.264/AAC [Big Buck Bunny](https://www.bigbuckbunny.org/)
excerpt © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
Use the [E43](../e43-audio/) private audio monitor and [E44](../e44-sound/)
setup. No physical GPU, sound card or HDR display. Run from the root.
Both release builds used the same checkout in sequence. The following
uses temporary source directories to keep the host tree clean.

```bash
set -euo pipefail
bash scripts/fetch-real-clips.sh --sample
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
d=$(mktemp -d)
e=experiments/e47-frame-move
for mode in before after; do
  rev=d12713d
  if [ "$mode" = after ]; then rev=e2b50dc; fi
  mkdir "$d/$mode"
  git archive "$rev" lab crates Cargo.lock Cargo.toml rust-toolchain.toml | tar -xC "$d/$mode"
  cargo build --locked --release --manifest-path "$d/$mode/Cargo.toml" -p gpui-av-lab --example pacing
  cp target/release/examples/pacing "$d/$mode/player"
done
for trial in paired repeat confirm; do
  GPUI_AV_GSTREAMER_STATS=1 python3 experiments/e43-audio/measure.py "$d/before/player" \
    --video --candidate "$d/after/player" > "$d/$trial.jsonl" 2>"$d/$trial.log"
  grep 'frames copied at' "$d/$trial.log" > "$d/$trial.txt"
done
# The previous manifest supplies SmallVec only to this comparison.
cp "$e/construct.rs" "$d/before/lab/examples/"
cargo build --locked --release --manifest-path "$d/before/Cargo.toml" -p gpui-av-lab --example construct
for size in 640:360 1920:1080 3840:2160; do
  ffmpeg -v error -ss 4 -i 'clips/real/Big Buck Bunny.mp4' -frames:v 1 -vf "scale=$size" \
    -pix_fmt bgra -f rawvideo - | target/release/examples/construct
done > "$d/construct.jsonl"
python3 "$e/report.py" "$d"
clip=$(sh experiments/e28-captions/fixture.sh)
for mode in before after; do
  python3 experiments/e29-preroll/pixels.py "$d/$mode/player" "$clip" --check > "$d/$mode-pixels.jsonl"
done
diff "$d/before-pixels.jsonl" "$d/after-pixels.jsonl"
```

## Credits

The Servo Project Developers' [SmallVec 1.16.5 repetition](https://github.com/servo/rust-smallvec/blob/6e900059c51b7c0f5580e13e9e215a50b6be9d27/src/lib.rs#L2055-L2072)
and [array conversion](https://github.com/servo/rust-smallvec/blob/6e900059c51b7c0f5580e13e9e215a50b6be9d27/src/lib.rs#L2278-L2283)
explain the allocation difference. The image-rs contributors'
[image 0.25.10 Frame clone](https://github.com/image-rs/image/blob/76e57184f22772dad1138e96954e57945406b15e/src/animation.rs#L48-L56)
copies the buffer. Both package manifests specify MIT OR Apache-2.0.
Zed Industries' [RenderImage](https://docs.rs/crate/gpui-pre/0.3.16/source/src/assets.rs)
in gpui-pre 0.3.16 accepts either input under Apache-2.0. Verified
against the locked crate sources and manifests. See [E43 credits](../e43-audio/#credits-and-licenses)
for FFmpeg, PulseAudio and the matching tools. No external source,
media or binaries bundled.

## [Construction results](construct.jsonl)

[Standalone comparison](construct.rs) using the exact old and new
constructors in one release binary, alternating ABBA twice for each
size. FFmpeg decodes and scales one frame at four seconds outside the
timer. Repeat the first copy from borrowed BGRA, wrap the frame and
replace the previous Arc. Check allocation identity on every iteration
and byte equality before and after each batch. Medians in ms per frame.
These are warm single-frame loops. No decoder, GPUI window, upload or
display in the timed section. No inference about 1080p or 4K playback.

| Input | Iterations per batch | Wall time clone → move | Process CPU time clone → move |
| --- | ---: | ---: | ---: |
| 640×360 | 240 | 0.110 → 0.054 | 0.110 → 0.054 |
| 1920×1080 | 48 | 1.485 → 0.759 | 1.486 → 0.759 |
| 3840×2160 | 12 | 13.928 → 4.283 | 13.828 → 4.283 |

## First two playback series

[Initial](paired.jsonl) and [repeat](repeat.jsonl) each used ABBA
twice with fresh player processes and live controls, 800×530 window
and 800×450 picture. Start near the same three-second scene, measure
ten seconds of playback, pause for two seconds, then seek twenty
times. CPU is percent of one core excluding Xvfb. RSS is MiB, sampled
near the end of playback and 500 ms after release. GStreamer statistics
were enabled for both. [Initial](paired.txt) and [repeat](repeat.txt)
per-frame costs average across the whole session including preroll
and seeks. Copy includes mapping and construction. Paint includes
GPUI image submission and retiring the previous image, excluding the
later renderer pass.

Use the [E45](../e45-sampling/) pair checks. The initial baseline's
first run ended with a picture 142 ms behind the clock. Its span was
237 intervals, with 235 submissions and three reported drops. Exclude
both sides of that pair for a residual of −1. [E46](../e46-buffered/)
explains how a stale picture can skew the boundaries. Keep every other
trial, including large stalls. Medians except totals.

| Metric | Initial, three pairs | Repeat, four pairs | Pooled, seven pairs |
| --- | ---: | ---: | ---: |
| CPU % | 74.38 → 37.88 | 30.84 → 30.81 | 32.17 → 36.28 |
| Active RSS | 166.72 → 165.15 | 166.80 → 165.18 | 166.72 → 165.15 |
| Copy ms | 2.19 → 0.72 | 0.495 → 0.185 | 0.50 → 0.23 |
| Paint ms | 1.10 → 0.21 | 0.170 → 0.175 | 0.19 → 0.20 |
| First picture ms | 549 → 407 | 454 → 434 | 456 → 407 |
| Paused CPU % | 5.05 → 0.59 | 0.48 → 0.84 | 0.59 → 0.59 |
| Seek p95 ms | 161.56 → 62.42 | 57.78 → 56.75 | 64.67 → 61.35 |
| Peak picture clock difference ms | 137.66 → 126.52 | 46.73 → 30.25 | 53.51 → 35.00 |
| Released RSS | 161.84 → 160.94 | 162.35 → 161.15 | 162.09 → 160.94 |
| Submissions | 656 → 714 | 953 → 932 | 1609 → 1646 |
| Reported drops | 64 → 5 | 7 → 28 | 71 → 33 |

One candidate interval spanned 239 pictures. Total intervals were
1,680 before and 1,679 after. All 280 matched seeks hit the exact
timestamp. Largest soundtrack offset change over five seconds was five
samples before and one after. No physical A/V synchronization claim.

RSS fell in all seven pairs, by a median 1.04 MiB within pairs.
CPU fell in four pairs with a paired median change of −1.75 points,
but the pooled group median rose. Two baseline runs lost 24 and 40
pictures. A candidate repeat lost 27. Neither series demonstrates
consistent full-player CPU or delivery improvement. Adopt the change
for the eliminated copy and lower RSS. Keep the CPU and delivery
targets open.

## Captioned picture check

Reused [E29](../e29-preroll/) on the E28 remux without re-encoding.
All nine SHA-256 hashes of the 800×450 picture matched between
[before](before-pixels.jsonl) and [after](after-pixels.jsonl).
At four and twelve seconds embedded captions matched the sidecar and
differed from the empty track. At seven seconds all three matched.
The control bar is outside the hash because subtitle selection changes.

## [Confirmation](confirm.jsonl) and decision

Added one more four-pair block after the severe outliers on opposite
builds. Same protocol, same binaries, [statistics enabled](confirm.txt).
No outliers removed. All four pairs passed the E45 audit. Use all
eleven matched pairs for the overall result.

| Metric | Confirmation | All matched pairs |
| --- | ---: | ---: |
| CPU % | 33.99 → 30.19 | 32.81 → 31.31 |
| Active RSS | 166.48 → 165.01 | 166.60 → 165.15 |
| Copy ms | 0.725 → 0.230 | 0.63 → 0.23 |
| Paint ms | 0.245 → 0.165 | 0.21 → 0.17 |
| First picture ms | 352 → 324 | 429 → 363 |
| Paused CPU % | 0.52 → 0.66 | 0.53 → 0.63 |
| Seek p95 ms | 55.38 → 56.77 | 58.65 → 60.37 |
| Peak picture clock difference ms | 83.25 → 32.83 | 53.70 → 35.00 |
| Released RSS | 161.84 → 160.42 | 161.89 → 160.89 |
| Submissions / intervals | 956/960 → 959/960 | 2565/2640 → 2605/2639 |
| Reported drops | 4 → 1 | 75 → 34 |

RSS fell in ten pairs, with a median paired saving of 1.04 MiB.
CPU fell in seven pairs. The group median for paused CPU and seek p95
rose. All 440 matched seeks were exact. Neither group reliably reached
the CPU or delivery goal. The strongest evidence is ownership identity,
the isolated construction times and the repeatable RSS difference.
The platform probes in [E40](../e40-native/) are independent.

## Fresh external reference

Use the unpatched after build from the first loop, without GStreamer
timing logs. Repeat [E44](../e44-sound/) with mpv 0.40.0 software
decode and x11, controller visible. Both players use PulseAudio.
The interfaces differ. See the [mpv implementation and license
record](../e13-reference/#attribution-and-verification). The external
Debian build is GPL-3.0-or-later and is never linked or distributed.

```sh
python3 experiments/e43-audio/measure.py "$d/after/player" --video > "$d/reference.jsonl"
python3 experiments/e44-sound/report.py "$d/reference.jsonl"
```

[Four fresh pairs](reference.jsonl), medians except total losses.

| Metric | mpv x11 | gpui-av stock |
| --- | ---: | ---: |
| CPU % | 19.10 | 30.69 |
| Active RSS MiB | 80.82 | 165.30 |
| CPU % including sound server over eight seconds | 21.31 | 32.75 |
| Paused CPU % | 0.00 | 0.52 |
| Startup event ms | 282 | 437 |
| Reported drops | 1 renderer, 0 decoder | 4 |

mpv used less CPU and memory in all four pairs. Median within-pair
gaps were 13.15 CPU points and 84.30 MiB RSS. One GPUI run used
29.67% CPU but lost one picture. Three picture spans covered 240
intervals each and one covered 238. GPUI submitted 954 of 958 with
no unexplained intervals. Both soundtracks matched above 0.998 with
zero change in sample offset over five seconds.

Startup measures playback restart from launch in mpv and the first
picture submission from window creation in GPUI. mpv restarted after
one seek in 41.61 ms and reported 0.054 ms end A/V offset. All 80
GPUI seek pictures matched with a median p95 of 57.48 ms. Median
peak picture clock difference was 35.79 ms and released RSS was
160.42 MiB. Startup, seek, synchronization and loss counters measure
different events between players. No physical timing or scanout
claim. See [E43](../e43-audio/) for the separate audio-only comparison.

## Interim CPU target

After these trials we accepted 30.x% for the current milestone.
Use raw CPU below 31% for the count. Keep the same pair exclusions
and distinguish the runs that also reported zero drops. The
[report](report.py) prints both counts for matched before/after
series. This change affects interpretation only.

| Full player series | Median CPU | Within target | Within target and zero drops |
| --- | ---: | ---: | ---: |
| Before move | 32.81% | 2/11 | 1/11 |
| After move | 31.31% | 5/11 | 3/11 |
| Fresh stock vs mpv, GPUI rows | 30.69% | 3/4 | 0/4 |
| [E48](../e48-direct/) stock | 32.08% | 4/8 | 4/8 |
| E48 immediate staging | 33.42% | 1/8 | 0/8 |

The fresh reference median meets the interim CPU target. That did
not repeat across the other series. Keep the stock renderer and
prioritize reliable delivery and resident memory. Zero reported drops
cannot establish physical presentation.

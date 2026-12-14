# E49 — Can the next frame reuse the last retired image?

[E17](../e17-lifetime/) tried a spare allocation before we discovered
that constructing RenderImage copied every pixel a second time.
[E47](../e47-frame-move/) removed that copy. Test reuse again against
e305233. Keep explicit image retirement on both sides to isolate the
new ownership transfer from E17's switch to automatic atlas cleanup.

## Design

The [experimental diff](recycle.patch) adds E17's consuming accessor
to a private GPUI copy. After a successful upload, request removal of
the previous image via the usual window API. Only recover the previous
allocation if Arc::try_unwrap confirms exclusive ownership. A remaining
reader prevents reuse. The next packed BGRA copy overwrites all bytes
and creates a fresh image ID. Padded frames keep the stock copy path.
The session uses one nonblocking slot. A busy slot or different length
falls back to ordinary allocation. A paused or hidden session can retain
up to 1 MiB of spare capacity until release. Larger pictures do not
qualify. No decoder pool changes, texture reuse, unsafe access to the
image or hardware sharing. This still copies a borrowed decoder frame.

## Reproduction

Same [E47 Linux host and audio setup](../e47-frame-move/#reproduction).
Debian 13, Xeon Platinum 8573C, four-core quota and 16 GiB. Xvfb
1280×800 at 1× with Mesa lavapipe software Vulkan, Rust 1.100.1,
GPUI 0.3.16 and GStreamer 1.26.2. No GPU, sound card or HDR screen.
Use ImageMagick and xwininfo on a dedicated X display, the private
[E43](../e43-audio/) PulseAudio monitor and FFmpeg. The verified
640×360 AVC/AAC sample plays at 800×450 with live controls in an
800×530 window. No overlay. Run from the repository root.

```bash
set -euo pipefail
bash scripts/fetch-real-clips.sh --sample
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
e=experiments/e49-recycle
d=$(mktemp -d)
mkdir "$d/base"
git archive e305233 crates lab Cargo.toml Cargo.lock rust-toolchain.toml | tar -xC "$d/base"
cargo build --locked --release --manifest-path "$d/base/Cargo.toml" -p gpui-av-lab --example pacing
cp target/release/examples/pacing "$d/stock"
bash "$e/prepare.sh" "$d/app"
cargo build --offline --release --manifest-path "$d/app/Cargo.toml" -p gpui-av-lab --example pacing
cp target/release/examples/pacing "$d/recycled"
clip=$(sh experiments/e28-captions/fixture.sh)
export GPUI_AV_GSTREAMER_STATS=1
for mode in stock recycled; do
  python3 experiments/e29-preroll/pixels.py "$d/$mode" "$clip" --check >"$d/$mode-pixels.jsonl"
done
diff -u "$d/stock-pixels.jsonl" "$d/recycled-pixels.jsonl"
for trial in paired repeat; do
  python3 experiments/e43-audio/measure.py "$d/stock" --video --candidate "$d/recycled" \
    >"$d/$trial.jsonl" 2>"$d/$trial.err"
  grep -E 'frames copied at|[0-9]+ reuses$' "$d/$trial.err" >"$d/$trial.txt"
done
python3 -m unittest discover "$e"
python3 "$e/report.py" "$d"
```

## Attribution

Zed Industries' [image storage](https://docs.rs/crate/gpui-pre/0.3.16/source/src/assets.rs)
and [window retirement](https://docs.rs/crate/gpui-pre/0.3.16/source/src/window.rs),
Copyright 2022 - 2025 Zed Industries, Inc.,
[Apache-2.0](../../patches/LICENSE-APACHE). Verified the published
manifest. Preparation checks the archive SHA-256, keeps the original
license and marks the GPUI modification. The slot and retirement
experiment are ours. Credit Daniel Bohan Zhu's [gpui-media](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/lib.rs)
for in-scene rendering inspiration ([Apache-2.0 option](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/Cargo.toml)).
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). See
[E43 credits](../e43-audio/#credits-and-licenses) for monitoring and
analysis tools. No media, codecs or binaries included.

## Checks and first four pairs

All nine [stock](stock-pixels.jsonl) and [candidate](recycled-pixels.jsonl)
picture hashes matched. At four and twelve seconds embedded and sidecar
captions matched and differed from an empty track. At seven seconds all
three matched. The [caption run](recycled-pixels.txt) reused 331 of 339
allocations. The picture checks use a remux with the same video stream.
The controls are outside the hashed area.

[Initial trials](paired.jsonl) used ABBA twice, one fresh process each.
Warm to the same three-second scene, measure ten seconds with sound,
pause for two, seek twenty times and release. Process CPU is percent
of one core excluding Xvfb. RSS in MiB at the end of playback and
500 ms after release. Copy and paint are medians of per-session means
including startup and seeks. Paint includes retirement. Compare group
medians except totals for pictures. Also test the direction of each
paired change. The per-session reuse count covers all copies, including
those outside the ten-second measurement. The video audit uses packet
intervals. Neither submission nor the virtual sound monitor proves
physical A/V synchronization.

All four initial pairs passed E45's checks. The [timing records](paired.txt)
show 1321 reuses in 1337 copies. CPU fell in only one pair despite the
lower group median. The median within-pair change was +1.12 CPU points
and +0.30 MiB active RSS. All 160 paused seek timestamps matched.

## Repeat and decision

[Four more pairs](repeat.jsonl) with the same binaries and
[statistics](repeat.txt). All passed the audit. Stock → reuse.

| Metric | First four | Repeat | All eight |
| --- | ---: | ---: | ---: |
| CPU % | 34.85 → 33.25 | 36.23 → 39.10 | 35.94 → 36.40 |
| Active RSS MiB | 167.10 → 167.52 | 166.93 → 167.90 | 167.10 → 167.74 |
| Copy ms | 0.435 → 0.215 | 0.230 → 0.365 | 0.300 → 0.280 |
| Paint ms | 0.260 → 0.185 | 0.195 → 0.235 | 0.195 → 0.215 |
| First picture ms | 586 → 473 | 434 → 424 | 475 → 459 |
| Paused CPU % | 0.55 → 0.54 | 0.70 → 0.48 | 0.55 → 0.50 |
| Seek p95 ms | 62.58 → 54.86 | 61.83 → 70.13 | 61.83 → 65.17 |
| Peak picture clock difference ms | 42.59 → 33.42 | 39.10 → 52.59 | 39.10 → 42.61 |
| Released RSS MiB | 162.23 → 161.59 | 162.89 → 162.70 | 162.46 → 162.40 |
| Submissions / intervals | 955/960 → 955/959 | 957/960 → 955/960 | 1912/1920 → 1910/1919 |
| Reported losses | 5 → 4 | 3 → 5 | 8 → 9 |

The candidate reused 2636 of 2674 allocations (98.6%). The copy
improvement reversed in the repeat. CPU fell in two pairs and active
RSS in three. Median paired changes were +1.12 CPU points, +0.78 MiB
active and −0.30 MiB released. Only one stock run reached the interim
CPU target, with zero drops. No candidate run did. All 320 paused
seeks matched. Soundtrack offsets changed by at most one sample over
five seconds.

Keep stock GPUI. The high reuse rate gives no reason to expose a new
upstream API for this workload. Reusing storage still requires a full
CPU copy and another GPUI upload. Focus on avoiding those transfers.
The higher stock CPU here than in E47 illustrates the need for matched
controls. This comparison does not establish a regression in stock.
There is no new unmounted or audio-only result. Those routes never
retire an uploaded picture in this test design.

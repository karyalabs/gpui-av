# E56 — How long was a replaced picture available?

[E55](../e55-drops/) identifies pending pictures overwritten before
consumption. Do those pictures wait a whole frame for the UI, or does
another picture arrive almost immediately?

## Measurement

Apply [this lab-only patch](trace.patch) to E55. Mark each insertion
into the one-slot inbox with a monotonic timestamp. On foreground
`present_frame`, mark any pending picture. Reset both marks at take.
For replacements of distinct known timestamps in visible playback,
write one line after unlocking.

    E56 old_pts_ns new_pts_ns time_in_inbox_us foreground_mark_us

A negative mark means no observed foreground callback since the last
take. A zero can include a callback for an earlier picture in the
same chain. A mark can belong to a pending notification for an older
picture. Paint can also take place independently of a notification.
These timings describe the inbox, excluding decode, conversion and
the preceding copy. They cannot establish when pixels reached a screen.

Group by session using the final GStreamer statistics line. Count
only pairs after the starting picture through the ending picture,
checking against each interval's replacement counter. Keep warmup
events in the raw files. Treat an interval shorter than half of
1/24 s (20.83 ms) as a short opportunity to draw. This threshold
only describes the verified clip. It does not change playback.

## Reproduce

Same [machine and protocol as E55](../e55-drops/#protocol).
Debian 13, Xeon Platinum 8573C with four-core quota and 16 GiB,
Mesa lavapipe, Xvfb 1280×800 at 1×, Rust 1.100.1, GStreamer 1.26.2,
stock GPUI 0.3.16. Visible 800×530 player with controls. Sound via
the [E43](../e43-audio/) monitored virtual sink for normal runs
and foreground stalls. Whole-process stops use E35's muted mode.
No overlay, hardware GPU, speakers or display timing measurement.

```bash
set -eu
bash scripts/fetch-real-clips.sh --sample
d=$(mktemp -d)
e=experiments/e56-handoff
mkdir "$d/src"
git archive e003999 | tar -xC "$d/src"
export CARGO_TARGET_DIR="$PWD/target" GSETTINGS_BACKEND=memory
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export GPUI_AV_GSTREAMER_STATS=1
for build in base traced; do
    if [ "$build" = traced ]; then
        (cd "$d/src" && patch -p1) < "$e/trace.patch"
    fi
    (cd "$d/src" && cargo build --locked --release -p gpui-av-lab --example pacing)
    cp target/release/examples/pacing "$d/$build"
done
python3 experiments/e43-audio/measure.py "$d/base" --video --candidate "$d/traced" > "$d/stock.jsonl" 2> "$d/stock.err"
python3 experiments/e55-drops/diagnose.py run "$d/traced" > "$d/controls.jsonl" 2> "$d/controls.err"
python3 "$e/repeat.py" "$d/traced" > "$d/repeat.jsonl" 2> "$d/repeat.err"
for group in stock controls repeat; do
    grep -E '^(E56 |gpui-av-gstreamer: [0-9]+ frames copied at)' "$d/$group.err" > "$d/$group.txt"
done
python3 experiments/e45-sampling/audit.py "$d/stock.jsonl"
python3 experiments/e55-drops/diagnose.py "$d"
python3 "$e/analyze.py" "$d"
python3 -m unittest discover -s "$e"
```

## Results

Medians for CPU (% of one core) and active RSS (MiB). Counts are
totals over ten-second windows. See the [paired](stock.jsonl),
[additional](repeat.jsonl) and [stress](controls.jsonl) runs with
their respective [paired](stock.txt), [additional](repeat.txt)
and [stress](controls.txt) traces.

| Case | Runs | CPU % | RSS | Submitted / intervals | Losses | Replaced |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| E55 | 4 | 39.43 | 166.40 | 949/960 | 11 | 6 |
| With timing | 4 | 39.32 | 166.34 | 959/960 | 1 | 1 |
| Additional timing runs | 8 | 32.54 | 166.58 | 1911/1920 | 9 | 9 |
| Foreground blocked 250 ms | 2 | 38.15 | 166.75 | 466/479 | 13 | 12 |
| Process stopped 800 ms | 2 | 32.44 | 169.13 | 430/480 | 50 | 2 |

All four pairs passed E45. Paired median CPU change was −0.62
percentage points with two pairs lower. Paused CPU rose in all
four pairs (medians 0.63% → 0.74%). Median first picture was
642 → 533 ms, seek p95 79.41 → 83.22 ms, peak picture clock
difference 58.01 → 37.62 ms and released RSS 161.92 → 161.51 MiB.
The trace adds a lock and timing calls. Keep it out of production.
The loss difference in this short series cannot establish improvement.

In each foreground stall, five pending pictures near the injected
delay waited 36–47 ms each before replacement. In the first stall
the foreground callback had already run before the chain of
replacements. In the second there was no foreground mark during
that chain. The process stops lost 48 pictures upstream or at the
sink. Counting only replacements would have missed most of them.

Across the twelve ordinary traced windows, all ten losses were
replacements in just three windows. Five pictures were available
for under 20.83 ms. Five waited at least 40 ms, including three
without a foreground mark and two with one. All twenty sessions
reconciled against the packet index and all 400 seeks were exact.
The monitored soundtrack checks passed wherever sound was enabled.

These observations rule out a single explanation based on how much
time GPUI had to draw. They do not identify which thread was busy.
Keep the one-slot inbox. Before adding buffering, compare scheduler
delays on the media and foreground threads with time spent rendering
under a repeatable load. Track clock error as well as replacements.

## Attribution

Original timing instrumentation for gpui-av. See [E55](../e55-drops/#attribution)
for GStreamer contributors, implementation links and LGPL source notices,
and [E43](../e43-audio/#credits-and-licenses) for soundtrack checks.
[Big Buck Bunny](https://www.bigbuckbunny.org/) © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No media or third-party implementation bundled.

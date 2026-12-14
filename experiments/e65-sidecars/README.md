# E65 — What does a long subtitle track cost per frame?

The prior sidecar reader kept a table of all lines while parsing, then
searched every cue that had started on each lookup. Compare two ways
to skip expired cues without storing another per-cue index.

* Search by end time when ends are ordered. Nested cues break the
  ordering and require falling back to a full prefix scan.
* Remember the longest duration D. At time t, any cue starting at or
  before t − D must have ended. Search for both bounds by start time,
  then check ends within that slice. This works after arbitrary seeks
  and keeps stable order for equal starts. One very long cue can still
  widen the search to the entire prefix.

Choose the second. It adds one duration per track. The parser also
consumes lines directly, avoids intermediate vectors for timestamps
and text and skips markup processing for plain lines. Reject times
outside the supported millisecond range instead of overflowing.

## Isolated CPU and memory

Linux, Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Rust
1.100.1, release opt-level 2, 64 codegen units. Baseline 21a5660 and
the same build with only subtitles.rs changed. Four fresh processes
per version per file, ABBA twice. Medians of process CPU for one parse
and 20,000 nonsequential queries per process, peak RSS from Linux
VmHWM including the input and runtime. Each file contains one cue per
second. Nested tracks extend every seventeenth cue to four seconds.
Queries hash the starts in order. All digests matched across builds
and strategies. See results.txt for the original isolated run.

| Cues | Parse CPU (ms) | Lookup CPU (ns) | Peak RSS (KiB) |
| --- | ---: | ---: | ---: |
| 120 | 0.155 → 0.103 | 105.5 → 88.5 | 1,318 → 1,318 |
| 7,200 | 8.93 → 3.32 | 2,998.5 → 178.5 | 2,694 → 2,296 |
| 7,200 nested | 7.69 → 6.05 | 3,430.5 → 194 | 2,714 → 2,294 |
| 36,000 nested | 37.83 → 19.22 | 16,839.5 → 586.5 | 8,234 → 6,638 |

The baseline executable also compared the two algorithms directly.
Ordered-end lookup took 206 ns on the two-hour ordinary track and
3,048 ns with nesting. The duration approach took 203 and 251 ns.
These small absolute costs apply only when sidecar captions are used.

## Playback check

Same stock GPUI 0.3.16, GStreamer 1.26.2, 800×530 player with controls,
software Vulkan on Xvfb 1280×800. Both builds attach the same 7,200
nested cues to the verified 640×360 24 fps H.264/AAC film. The short
excerpt exercises the start of that track. Only the isolated test above
queries the full two hours. No overlay or changes to decoder or sound.

Eight matched pairs with private monitored sound, two ABBA ABBA series
with reversed labels in the repeat, three seconds warmup, ten seconds
active and two paused. Medians except counts. CPU is percent of one core.

| Full captioned player | Before | After |
| --- | ---: | ---: |
| Active CPU | 40.44% | 35.77% |
| Active RSS (MiB) | 168.89 | 168.52 |
| Submitted pictures | 1,895/1,920 | 1,899/1,919 |
| Drops | 25 | 20 |
| First picture (ms) | 424 | 516 |
| Paused CPU | 0.59% | 0.61% |
| Seek p95 (ms) | 79.14 | 81.91 |
| Max clock drift (ms) | 48.77 | 57.13 |
| RSS after release (MiB) | 159.21 | 158.93 |

All 320 seeks were exact. RSS fell in seven pairs, CPU in five.
The initial drop totals were 22 → 6 and the repeat gave 3 → 14.
First picture was slower in six pairs. The isolated costs are too
small to explain the playback CPU gap. Keep sustained CPU and frame
delivery open. No inference about uncaptioned playback, physical
scanout or speaker sync.

## Reproduction and sources

Use the Linux [E43 sound setup](../e43-audio/) with a virtual display
and no physical audio devices. From this revision run
`bash scripts/fetch-real-clips.sh --sample` and
`bash experiments/e65-sidecars/run.sh`. To audit the stored runs,
use `python3 experiments/e65-sidecars/measure.py --report`.

* [Big Buck Bunny](https://www.bigbuckbunny.org/) © 2008 Blender Foundation,
  [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Unmodified
  excerpt with independently generated test subtitles.
* The search bound follows directly from the project's exclusive cue
  end rule and Rust's [partition_point](https://doc.rust-lang.org/std/primitive.slice.html#method.partition_point).
  No third-party algorithm or source incorporated. The lab uses Paul
  Colomiets' [cpu-time 1.0.0](https://docs.rs/crate/cpu-time/1.0.0/source/Cargo.toml)
  under MIT or Apache 2.0, already a dependency.

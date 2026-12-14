# E64 — Can we bound memory for the local MP4 video probe?

The GStreamer backend checks local MP4 video dimensions and colour on
open. The previous reader copied the whole movie box, including sample
tables it never consulted. Follow the first video track through bounded
box headers, seek over unrelated payloads and read only the fields we
need. Keep the existing 64 MiB acceptance limit. Text extraction still
loads the movie box for cue tables. Audio-only skips this video probe.

## Direct comparison

Baseline [79785f0](https://github.com/karyalabs/gpui-av/tree/79785f07676d0083478e71fa0e885c5a42a32c10)
versus the new reader. Four fresh processes per build per input, ABBA
twice, warm file cache. Each iteration constructs a new buffered reader
on an open file. Report medians of per-process means. Read counts
include read-ahead. Peak RSS includes the whole probe process.

| Input | Bytes read before → after | Wall time per call | Peak RSS (KiB) |
| --- | ---: | ---: | ---: |
| Original, 20,000 calls | 45,258 → 16,384 | 3.876 → 2.203 µs | 1,132 → 1,104 |
| Padded, 4 calls | 33,632,458 → 40,960 | 34.758 ms → 8.59 µs | 33,862 → 1,100 |

The stress input moves the movie box to EOF and inserts a sparse 32 MiB
free box inside it. The original media offsets stay fixed. This isolates
the cost of a large skipped field. **The 32 MiB saving only applies to
this synthetic probe.** Both readers returned identical descriptions
on both inputs and 200 generated layouts covering multiple codecs,
extended headers, alternate ordering and deterministic mutations.

## Playback checks

Debian 13, Xeon Platinum 8573C, four-core quota, 16 GiB, Xvfb 1280×800,
software Vulkan, GStreamer 1.26.2, stock GPUI 0.3.16, Rust 1.100.1,
release opt-level 2 with 64 codegen units. No overlay. All playback
uses the original SHA-256 checked 640×360 24 fps H.264/AAC film.
Separate windowless and full controls runs, ten seconds each after
warmup. The full player uses the [E43 private audio sink](../e43-audio/)
and [E45 timestamp checks](../e45-sampling/). In the second series the
candidate ran first. The report swaps the raw labels back before pooling.
CPU is process time as a percent of one core.

| Eight pairs per route, medians except counts | Windowless before → after | Full player before → after |
| --- | ---: | ---: |
| Active CPU (%) | 4.50 → 4.71 | 31.79 → 34.24 |
| Active RSS (MiB) | 65.92 → 66.01 | 166.96 → 167.03 |
| Playing / first picture (ms) | 167.7 → 160.9 | 445.6 → 404.5 |
| Paused CPU (%) | 0.154 → 0.152 | 0.546 → 0.485 |
| Seek / per-run p95 (ms) | 29.87 → 31.35 | 61.38 → 64.44 |
| Max clock drift (ms) | — | 55.88 → 64.56 |
| RSS after drop (MiB) | 67.70 → 67.82 | 160.94 → 160.75 |
| Reported drops, total | 5 → 0 | 15 → 6 |
| Pictures submitted, total | 0 → 0 | 1,904/1,919 → 1,914/1,920 |

All 320 full-player seeks landed exactly. Submission does not verify
scanout. The first four pairs measured 36.77 → 32.65% CPU, reversing
order gave 30.82 → 34.79%. The median paired change across all eight
was +0.40 percentage points. The probe runs only during open. No evidence
of a sustained CPU or RSS improvement, or a reliable first-picture gain.
Adopt it for bounded temporary memory and reduced input reads.

An earlier prototype using separate absolute top-level seeks read
24,576 bytes on the original. Its four full-player pairs measured
36.12 → 41.03% CPU, 167.17 → 167.04 MiB and 5 → 23 drops. Those runs
are separate from the final comparison.

## Reproduction and credit

Run `bash experiments/e64-headers/run.sh` from this revision with the
[E43 dependencies](../e43-audio/) and a virtual display. Use a disposable
lab without physical sound devices. The script builds both versions from
one baseline, substituting only the reader. Run
`python3 experiments/e64-headers/report.py` for the stored measurements
with the original film available. FFprobe packet hashes, sizes, stream
indices and timestamps matched between original and padded files.
No media is redistributed.

* [Big Buck Bunny](https://www.bigbuckbunny.org/) © 2008 Blender Foundation,
  [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). The only
  modification for the stress case is container padding and relocation.
* Original implementation extending the project's
  [box reader](../../crates/gpui-av-remux/src/fragments.rs), ISO/IEC
  14496-12 box layout and 23091-2 colour codes. Uses Rust
  [relative seeks](https://doc.rust-lang.org/std/io/trait.Seek.html#method.seek_relative)
  and Linux VmHWM. No external parser code incorporated. Colour metadata
  checks do not establish HDR display capability.

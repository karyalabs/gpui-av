# E32 — Can a smaller relocation table reduce resident memory?

[E31](../e31-display/) found a 10.03 MiB file-backed proportional
memory gap between windowless gpui-av and mpv on Linux. Before
changing decode queues, test how much the executable contributes.
This experiment changes one linker flag on the final executable.
All crates, player features, source files and media stay the same.

## Approach

A position-independent Linux executable needs the dynamic loader to
adjust pointers when it starts. The stock backend executable here
has 58,876 relative relocations. On x86-64 a conventional RELA entry
takes 24 bytes. RELR encodes nearby addresses using bitmaps and keeps
the addends in the image. This can save pages touched during startup.
It does not change video buffers, shader execution or audio formats.

The [builder](build.sh) passes `-C link-arg=-Wl,-z,pack-relative-relocs`
only to the example being linked. It checks for the RELR dynamic tag
and the glibc loader requirement. Keep this a final application choice.
An older glibc loader may refuse to start the binary. A dependency
cannot safely decide the minimum system version for its host app.

## Setup

Debian 13 x86-64, glibc 2.41, Rust 1.100.1, LLD 23.1.5, stock
GPUI 0.3.16 and GStreamer 1.26.2. Intel Xeon Platinum 8573C, four-core
quota, 16 GiB. Xvfb 1280×800, Mesa lavapipe software Vulkan. No GPU
or sound card. Muted automatic audio fallback. No overlay. Same
SHA-256 verified 640×360 H.264/AAC *Big Buck Bunny* excerpt,
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Compare fresh processes in AB, BA, AB, BA order per mode. A uses
ordinary linking. B packs relative relocations. The full player uses
800×530 with controls and the stock image presenter. Unmounted video
decodes with no view. Audio-only disables video on the same MP4.
See [E13](../e13-reference/) for playback and seek boundaries.
Measure ten seconds after a three-second warmup, including all process
threads. CPU 100% means one core. RSS is process resident memory at
the end of the ten seconds. Active and released proportional set size
(PSS) split shared pages among users. Released PSS is measured 500 ms
after dropping the entity, with the window alive for the full player.

Independently sample the executable's mappings eight seconds after
launch via psutil. This includes private dirty pages within those
mappings and excludes separately loaded libraries. It is a different
measurement from total file-backed PSS. The lab binary includes GPUI,
the framework, dependencies and benchmark code. An existing app with
several players would share most of these pages.

## Results

| Size in bytes | Ordinary | Packed |
| --- | ---: | ---: |
| Backend RELA + RELR tables | 1,418,640 | 23,360 |
| Full player RELA + RELR tables | 1,511,160 | 24,456 |
| Backend executable | 42,749,576 | 41,354,448 |
| Full player executable | 45,999,032 | 44,512,392 |

Medians of four processes per build. Frame counts are totals over four
ten-second windows. A submitted picture does not prove scanout.

| [Visible player](full.jsonl) | Ordinary | Packed |
| --- | ---: | ---: |
| Executable mappings PSS MiB | 20.29 | 18.79 |
| Process RSS MiB | 170.61 | 169.50 |
| Active PSS MiB | 160.13 | 159.04 |
| File-backed PSS MiB | 67.48 | 65.97 |
| Released PSS MiB | 155.76 | 154.53 |
| Active CPU % | 35.13 | 33.90 |
| Paused CPU % | 0.51 | 0.68 |
| First picture ms | 406.08 | 481.72 |
| Median per-run p95 seek ms | 58.57 | 65.60 |
| Worst sampled clock offset ms, median | 53.04 | 37.86 |
| Submitted pictures | 953 | 959 |
| Reported drops | 6 | 1 |

RSS was lower in all four visible pairs. One pair used more CPU with
packing. The relative relocation table is used when loading the program.
These timings cannot establish a steady playback CPU or frame delivery
benefit. First picture and paused seek p95 both regressed in this
series. The clock offsets compare timestamps with the player clock,
not physical speaker output. The full player still misses the 30%
and zero-drop targets.

| Windowless mode | Video A | Video B | Audio A | Audio B |
| --- | ---: | ---: | ---: | ---: |
| Executable mappings PSS MiB | 10.92 | 9.59 | 10.94 | 9.44 |
| Process RSS MiB | 66.33 | 64.91 | 54.26 | 52.76 |
| Active PSS MiB | 64.71 | 63.36 | 52.50 | 50.99 |
| File-backed PSS MiB | 34.01 | 32.68 | 33.16 | 31.65 |
| Released PSS MiB | 66.98 | 65.58 | 53.28 | 51.86 |
| Active CPU % | 4.33 | 4.82 | 1.03 | 1.17 |
| Paused CPU % | 0.14 | 0.16 | 0.18 | 0.18 |
| Time to Playing ms | 194.44 | 165.97 | 160.70 | 147.89 |
| Paused seek ms | 27.10 | 28.77 | 2.66 | 2.22 |

[Unmounted video](backend.jsonl) counted 960 replacements per build
with no submissions or reported drops. [Audio-only](audio.jsonl)
kept video disabled. The windowless lab checks the player clock after
a paused seek. It does not measure sync to a display. RSS and PSS
snapshots are taken in succession and can differ slightly in timing.

## Decision

Keep the workspace defaults. The savings are per executable, not
per player instance. Windowless video CPU rose and the loader
requirement would narrow deployment. If your app already requires
glibc 2.36 or later on x86-64 Linux, test its final binary with
`cargo rustc --release --bin YOUR_BINARY -- -C link-arg=-Wl,-z,pack-relative-relocs`.
Check its dynamic tags and run it on the oldest supported system
before shipping. No GPUI fork or dependency change is involved.

## Reproduce

Use Linux x86-64, glibc 2.36 or later, a linker supporting the flag,
readelf, Python 3 and psutil. Start from the repository root on
`a673ee0` plus the experiment files, with an active display and
writable shader cache. Do not run other benchmarks at the same time.

```sh
set -eu
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
d=experiments/e32-relr
root=$(sh "$d/build.sh")
for mode in full backend audio; do
    python3 "$d/run.py" "$root" "$mode" > "$root/$mode.jsonl"
done
python3 experiments/e20-memory/summary.py "$root"/*.jsonl
python3 -m unittest discover -s experiments/e20-memory
```

## Credit

The [LLVM LLD developers](https://github.com/llvm/llvm-project/blob/llvmorg-20.1.8/lld/ELF/SyntheticSections.cpp#L2070-L2100)
document the bitmap encoding in their linker implementation
(Apache-2.0 WITH LLVM-exception per source header, linked revision
for explanation). The [GNU C Library developers](https://github.com/bminor/glibc/blob/glibc-2.41/elf/dynamic-link.h#L153-L182)
implement loading, © 1995–2025 Free Software Foundation, Inc.,
LGPL-2.1-or-later per header. [psutil](https://github.com/giampaolo/psutil/blob/master/LICENSE)
by Jay Loden, Dave Daeschler, Giampaolo Rodolà and contributors,
BSD-3-Clause, reads Linux process mappings. No external code copied.

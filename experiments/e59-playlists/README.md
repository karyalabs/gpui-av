# E59 — How much memory do repeated live playlist updates retain?

The loopback HLS proxy rewrites each upstream URI to a stable local
number. Both the reverse map and the numbered list originally kept
a private string, and each request copied the URL back out of the
list. Compare that with sharing the same immutable string between
the two indexes and any concurrent requests. No URL eviction or
change to origin, authentication, numbering or redirect policy.

## Reproduce

Linux Debian 13, Xeon Platinum 8573C with a four-core quota and
16 GiB, Rust 1.100.1. Run from the repository root. The script
builds two optimized copies of the remux crate in temporary folders,
appending the same private probe. No media files or network needed.

```bash
d=$(mktemp -d)
e=experiments/e59-playlists
python3 "$e/measure.py" 21bfc3e > "$d/results.jsonl"
python3 "$e/summary.py" "$d/results.jsonl"
```

Ten thousand synthetic live playlist updates per process. Six
two-second segments per update, advancing two at a time, for 20,004
distinct segment URLs. Resolve relative paths and rewrite with
the actual proxy code, then look up two segment URLs as requests
would. Compare bare URLs and URLs carrying a synthetic 160-character
signature. Eight fresh matched pairs per case, ABBA order repeated
four times. Assert a bijection between both indexes and compare
fingerprints covering every rewritten playlist and selected upstream
request across both builds. The fingerprints use the same Rust
toolchain and are only compared inside the series.

Measure process CPU including startup and teardown via Linux wait4,
and resident memory from smaps_rollup while the indexes are still
live. This is a proxy workload, with no player, decoder, rendering
or clock. Frame loss and A/V sync are inapplicable. Network latency
and physical playback are unmeasured.

## Results

[All trials](results.jsonl). Medians per process, including the table
and Rust runtime. CPU time covers 10,000 playlist refreshes and 20,000
request lookups. The last column is the median within-pair change.

| Segment URLs | Metric | Original | Shared handles and scheme check | Change |
| --- | --- | ---: | ---: | ---: |
| Bare | RSS KiB | 4540 | 3528 | −1012 |
| Signed | RSS KiB | 12086 | 7316 | −4772 |
| Bare | CPU ms | 80.39 | 69.67 | −6.87 |
| Signed | CPU ms | 109.97 | 90.10 | −20.08 |

Resident memory fell in all sixteen pairs in the first series. CPU fell in seven of
eight pairs per case. Output fingerprints matched within each case.
Sharing the URL bytes also avoids copying them when a request leaves
the table lock. Only the scheme needs a case-insensitive comparison,
so avoid allocating a lowercased copy of every resolved URL.

A [repeat](repeat.jsonl) also reduced RSS in all sixteen pairs.
Median paired savings were 1012 KiB and 4774 KiB. Signed URL CPU
fell in seven pairs, by a median 21.30 ms. Bare URL CPU rose by
a paired median 1.13 ms. Keep the memory saving and treat CPU
results for short URLs as inconclusive.

In a [separate earlier trial](shared-only.jsonl), sharing the indexes
alone reduced RSS by similar amounts. Median paired CPU increased
7.92 ms with bare URLs and decreased 12.17 ms with signed URLs.
The two series ran at different times. Do not attribute the entire
CPU difference to the scheme check.

The number of entries still grows with unique URLs for the lifetime
of the proxy. Retaining old segment numbers preserves seeking and
in-flight requests. This reduces the cost of each entry and does
not bound a long-running live stream's total memory.

## Scope

This experiment uses gpui-av's own URL table, playlist rewrite and
resolver. Credit the authors of [RFC 8216](https://www.rfc-editor.org/rfc/rfc8216)
and [RFC 3986 §5.2](https://www.rfc-editor.org/rfc/rfc3986#section-5.2)
for the protocol specifications. The probe uses independently
generated test data and the Rust standard library's
[Arc](https://doc.rust-lang.org/std/sync/struct.Arc.html).
No third-party code or media copied.

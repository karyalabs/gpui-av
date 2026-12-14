# Default MP4 check after the Matroska experiment

The MKV policy in [E53](../e53-workers/) is opt-in. Does the default
build still behave as before with the original file? Use stock GPUI,
no overlay or feature switches, the same Linux software rendering setup
as E53, the [E43 audio monitor](../e43-audio/) and the [E45 audit](../e45-sampling/).
The same SHA-256 checked MP4 plays in both builds. No remux.

Compare 93c468f with 72501fa. Initial baseline used the existing E51
binary with the same source code. Its lab instrumentation concerned
the separate backend example. Rebuild the baseline from an archive and
use matching executable names for the final two series. The rebuilt
candidate was byte-identical to the first candidate. Three seconds
of warmup, ten seconds active with sound, two paused, twenty paused
seeks and release. Four pairs per series in ABBA blocks. Xvfb, lavapipe,
800×530, stock controls. No physical sound or GPU verification.

## Results

[Audit of all 20 pairs](summary.txt). Each of the 40 runs reconciled
the reported counts with actual source timestamps. All 800 seeks
were exact. Maximum change in audio offset was one sample.

| Median except counts | Before | After | Median paired change |
| --- | ---: | ---: | ---: |
| Process CPU % of one core | 36.18 | 34.78 | +0.39 |
| Active RSS MiB | 166.47 | 166.80 | +0.42 |
| First picture ms | 446.81 | 412.62 | −54.06 |
| Paused CPU % | 0.649 | 0.503 | −0.100 |
| Seek p95 ms | 66.23 | 61.81 | −3.02 |
| Peak picture clock difference ms | 49.20 | 40.51 | −4.34 |
| Released RSS MiB | 161.59 | 162.40 | +0.82 |
| Submitted / intervals | 4773/4800 | 4744/4800 | |
| Drops | 27 | 56 | |

No evidence of a sustained CPU win. Only nine pairs had lower CPU.
Each build had one drop per run at the median. Three candidate runs
accounted for 40 of 56 losses (16, 10 and 14). Keep every run. The
first twelve pairs had 19 → 36 drops, the rebuilt eight had 8 → 20.
The candidate had fewer losses in one of five series. Investigate the
tail under controlled load before claiming delivery parity. The MP4
worker policy is unchanged and the Matroska option was off. This
comparison cannot isolate the cause of the difference.

## Reproduce

Use the E43 Linux environment and the E53 release flags. To obtain the
tested candidate after a squash merge, fetch refs/pull/118/head. The
following commands rebuild both versions as in the final two series.

```bash
set -eu
bash scripts/fetch-real-clips.sh --sample
git cat-file -e 72501fa^{commit} 2>/dev/null || git fetch origin refs/pull/118/head
d=$(mktemp -d)
export CARGO_TARGET_DIR="$PWD/target" GSETTINGS_BACKEND=memory
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
for rev in 93c468f 72501fa; do
  mkdir "$d/$rev"
  git archive "$rev" | tar -xC "$d/$rev"
  (cd "$d/$rev" && cargo build --locked --release -p gpui-av-lab --example pacing)
  cp target/release/examples/pacing "$d/$rev/"
done
export GPUI_AV_GSTREAMER_STATS=1
for name in clean again; do
  python3 experiments/e43-audio/measure.py "$d/93c468f/pacing" --video \
    --candidate "$d/72501fa/pacing" > "$d/$name.jsonl"
done
python3 experiments/e45-sampling/audit.py "$d/clean.jsonl" "$d/again.jsonl"
```

See E43 for the monitor credits and licensing. [Big Buck Bunny](https://www.bigbuckbunny.org/)
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
No media or third-party code included.

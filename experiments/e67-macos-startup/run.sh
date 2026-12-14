#!/usr/bin/env bash
# Run in the disposable build directory. Each process opens the same local file.
set -eu
clip=${1:?absolute sync.mp4 path}
mkdir results
for engine in gpui native; do
    for batch in 1 2 3 4 5; do
        # A new executable file for the first launch, then reuse it. OS caches stay warm.
        cp "$engine" "$engine-$batch"
        for mode in background focus covered; do
            for capture in capture off; do
                output="results/$batch-$mode-$capture-$engine"
                ./probe2 "$PWD/$engine-$batch" "$clip" "$mode" "$capture" >"$output" 2>&1
                grep -q '^stop ' "$output"
            done
        done
    done
done

# Reverse the background pair to separate first-use costs from capture costs.
for engine in gpui native; do
    for batch in 6 7 8 9 10; do
        cp "$engine" "$engine-$batch"
        for capture in off capture; do
            output="results/$batch-background-$capture-$engine"
            ./probe2 "$PWD/$engine-$batch" "$clip" background "$capture" >"$output" 2>&1
            grep -q '^stop ' "$output"
        done
    done
done

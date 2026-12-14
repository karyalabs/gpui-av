#!/bin/sh
# Run from the repository root on x86_64 Linux with glibc >= 2.36.
set -eu
root=$(mktemp -d)
for example in backend pacing; do
    for build in packed stock; do
        set --
        if [ "$build" = packed ]; then
            set -- -C link-arg=-Wl,-z,pack-relative-relocs
        fi
        cargo rustc --locked --release -p gpui-av-lab --example "$example" -- "$@" >&2
        out="$root/$example-$build"
        cp "${CARGO_TARGET_DIR:-target}/release/examples/$example" "$out"
        readelf -d "$out" >"$out.dynamic"
        if [ "$build" = packed ]; then
            grep -q '(RELR)' "$out.dynamic"
            readelf -V "$out" | grep -q GLIBC_ABI_DT_RELR
        elif grep -q '(RELR)' "$out.dynamic"; then
            echo "Stock executable already uses RELR" >&2
            exit 1
        fi
    done
done
echo "$root"

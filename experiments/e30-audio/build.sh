#!/bin/sh
# Build both Linux test executables from git archives without editing the checkout.
set -eu
root=$(mktemp -d)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
src=crates/gpui-av-gstreamer/src
for build in before after; do
    rev=e339cf4
    if [ "$build" = after ]; then rev=HEAD; fi
    tree="$root/$build-tree"
    mkdir "$tree"
    git archive "$rev" | tar -x -C "$tree"
    if [ "$build" = before ]; then
        # Copy just the test hook and test definition into the older tree.
        mkdir -p "$tree/$src/session"
        git show "HEAD:$src/session/pcm.rs" > "$tree/$src/session/pcm.rs"
        git show "HEAD:$src/pipeline.rs" | sed -n '/The E30 test process/,/^            }$/p' > "$root/hook"
        grep -q GPUI_AV_PCM_FD "$root/hook"
        sed -i "/let playbin_ref = Object(playbin);/r $root/hook" "$tree/$src/pipeline.rs"
        sed -i '/^    fn await_player(/i\    include!("session/pcm.rs");' "$tree/$src/session.rs"
    fi
    # Cargo can otherwise reuse the previous archive with the same package ID.
    touch "$tree/$src/lib.rs"
    (cd "$tree" && cargo test --locked --no-run -p gpui-av-gstreamer \
        --message-format=json > "$root/build.jsonl")
    binary=$(python3 -c 'import json,sys
print(next(x["executable"] for x in map(json.loads,sys.stdin) if x.get("executable") and x["target"]["name"]=="gpui_av_gstreamer"))' < "$root/build.jsonl")
    cp "$binary" "$root/$build"
done
if cmp -s "$root/before" "$root/after"; then
    echo "Cargo reused the same test binary" >&2
    exit 1
fi
echo "$root"

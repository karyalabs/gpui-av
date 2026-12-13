#!/bin/sh
# The published package leaves out the unrelated font-test assets and
# shader-test dependencies. Compile its actual atlas module in isolation.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
python3 scripts/prepare-gpui.py "$work/renderer"
cp Cargo.lock "$work/renderer/Cargo.lock"
cat >> "$work/renderer/Cargo.toml" <<'TOML'

[[test]]
name = "atlas"
path = "atlas.rs"
TOML
cat > "$work/renderer/atlas.rs" <<'RS'
use gpui_wgpu::WgpuContext;
#[path = "src/wgpu_atlas.rs"]
mod wgpu_atlas;
RS
cargo test --manifest-path "$work/renderer/Cargo.toml" --features test-support --test atlas

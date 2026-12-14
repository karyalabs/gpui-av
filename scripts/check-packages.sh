#!/usr/bin/env bash
# Package a disposable copy. Cargo only constructs its local registry for
# publishable packages. Never lift the publication guard in the checkout.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
case "$CARGO_TARGET_DIR" in
  /* | ?:/*) ;;
  *) CARGO_TARGET_DIR="$PWD/$CARGO_TARGET_DIR" ;;
esac
cp -R crates lab LICENSE Cargo.lock rust-toolchain.toml "$stage/"
cp scripts/desktop-smoke.rs "$stage/"
grep -qx 'publish = false' Cargo.toml
sed 's/^publish = false$/publish = true/' Cargo.toml > "$stage/Cargo.toml"
cd "$stage"

# Cargo 1.100.1 can lose the local registry checksum during
# verification. Build the actual tarballs together below instead.
cargo package --locked --workspace --exclude gpui-av-lab --no-verify
mkdir -p check/src/bin
cp Cargo.lock check/
cat >check/Cargo.toml <<'TOML'
[workspace]
resolver = "3"
members = ["gpui-av-*"]

[package]
name = "desktop-consumer"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
gpui = { package = "gpui-pre", version = "=0.3.16", default-features = false }
gpui-av-platform = "=0.1.0"

[target.'cfg(target_os = "linux")'.dependencies]
gpui-platform = { package = "gpui-pre-platform", version = "=0.3.16", features = ["font-kit", "x11", "wayland"] }

[target.'cfg(target_os = "macos")'.dependencies]
gpui-platform = { package = "gpui-pre-platform", version = "=0.3.16", features = ["font-kit", "runtime_shaders"] }

[target.'cfg(target_os = "windows")'.dependencies]
gpui-platform = { package = "gpui-pre-platform", version = "=0.3.16", features = ["font-kit"] }

# Resolve only the unpublished media crates locally. GPUI stays stock.
[patch.crates-io]
TOML
for dir in crates/*; do
  name=${dir##*/}
  archive="$name-0.1.0"
  # Rebuild changed sources even when tar entries carry Cargo’s fixed timestamp.
  tar -xzmf "$CARGO_TARGET_DIR/package/$archive.crate" -C check
  cmp LICENSE "check/$archive/LICENSE"
  printf '%s = { path = "%s" }\n' "$name" "$archive" >>check/Cargo.toml
done
cd check
cp gpui-av-platform-0.1.0/examples/{listen,play}.rs src/bin/
cp ../desktop-smoke.rs src/bin/
cargo build --workspace --lib
cargo build -p desktop-consumer --bins
cargo tree -p desktop-consumer -e normal --prefix none >deps
grep -Fx 'gpui-pre v0.3.16' deps
if grep -q '^gpui-av-player ' deps; then
  echo "unexpected controls dependency" >&2
  exit 1
fi

#!/usr/bin/env bash
# Bouwt SkirmTAK: tests, webapp (egui → wasm32 + wasm-bindgen) naar crates/skirmtak-ui/dist, en de server
# als statische binary (musl, met de webapp erin) voor x86_64 en aarch64 (Flipper One, Raspberry Pi, ...).
#   nix shell nixpkgs#wasm-bindgen-cli_0_2_129 -c scripts/build.sh            # alles
#   scripts/build.sh --snel                                                   # alleen x86_64
set -euo pipefail
cd "$(dirname "$0")/.."

[ -f crates/skirmtak/flows-ui/ui_static.tar.zst ] || scripts/flows-ui.sh
cargo test -q -p skirmtak
cargo build --release -p skirmtak-ui --target wasm32-unknown-unknown
rm -rf crates/skirmtak-ui/dist && mkdir -p crates/skirmtak-ui/dist
wasm-bindgen --target web --no-typescript --out-dir crates/skirmtak-ui/dist target/wasm32-unknown-unknown/release/skirmtak-ui.wasm
if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
    -o crates/skirmtak-ui/dist/skirmtak-ui_bg.opt.wasm crates/skirmtak-ui/dist/skirmtak-ui_bg.wasm
  mv crates/skirmtak-ui/dist/skirmtak-ui_bg.opt.wasm crates/skirmtak-ui/dist/skirmtak-ui_bg.wasm
fi
gzip -9 -c crates/skirmtak-ui/dist/skirmtak-ui_bg.wasm > crates/skirmtak-ui/dist/skirmtak-ui_bg.wasm.gz
rm -f crates/skirmtak-ui/dist/skirmtak-ui_bg.wasm
cp crates/skirmtak-ui/web/index.html crates/skirmtak-ui/dist/

mkdir -p dist
targets=(x86_64-unknown-linux-musl)
[ "${1:-}" = "--snel" ] || targets+=(aarch64-unknown-linux-musl)
for t in "${targets[@]}"; do
  rustup target add "$t" >/dev/null 2>&1 || true
  cargo zigbuild --release -p skirmtak --target "$t"
  cp "target/$t/release/skirmtak" "dist/skirmtak-${t%%-*}"
done
(cd dist && sha256sum skirmtak-* > SHA256SUMS)
ls -la crates/skirmtak-ui/dist dist

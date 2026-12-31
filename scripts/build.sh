#!/usr/bin/env bash
# Bouwt SkirmTAK: tests, webapp (egui → wasm32 + wasm-bindgen) naar crates/skirmtak-ui/dist, en de server
# als statische binary (musl, met de webapp erin) voor x86_64 en aarch64 (Flipper One, Raspberry Pi, ...).
#   nix shell nixpkgs#wasm-bindgen-cli_0_2_129 -c scripts/build.sh            # alles
#   scripts/build.sh --snel                                                   # alleen x86_64
#   scripts/build.sh --slim                                                   # lichte x86_64 zonder flows/QuickJS
set -euo pipefail
cd "$(dirname "$0")/.."

SLIM=0
[ "${1:-}" = "--slim" ] && SLIM=1
features=(--features iroh)   # iroh zit in de release-binaries; aanzetten met [iroh] enabled = true
prefix=skirmtak
if [ "$SLIM" -eq 1 ]; then
  features=(--no-default-features)
  prefix=skirmtak-slim
fi

if [ "$SLIM" -eq 0 ]; then
  [ -f crates/skirmtak/flows-ui/ui_static.tar.zst ] || scripts/flows-ui.sh
fi
cargo test --locked -q -p skirmtak-api
cargo test --locked -q -p skirmtak "${features[@]}"
cargo build --locked --release -p skirmtak-ui --target wasm32-unknown-unknown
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
cp crates/skirmtak-ui/web/tinyasr.{html,js} crates/skirmtak-ui/dist/

mkdir -p dist
files=()
targets=(x86_64-unknown-linux-musl)
[ "${1:-}" = "--snel" ] || [ "$SLIM" -eq 1 ] || targets+=(aarch64-unknown-linux-musl)
for t in "${targets[@]}"; do
  rustup target add "$t" >/dev/null 2>&1 || true
  cargo zigbuild --locked --release -p skirmtak "${features[@]}" --target "$t"
  file="$prefix-${t%%-*}"
  cp "target/$t/release/skirmtak" "dist/$file"
  files+=("$file")
done
(cd dist && sha256sum "${files[@]}" > SHA256SUMS)
ls -la crates/skirmtak-ui/dist dist

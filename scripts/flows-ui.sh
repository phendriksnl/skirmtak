#!/usr/bin/env bash
# Prepares the Node-RED editor that is embedded in the binary for the Flows tab (feature "flows"):
# crates/skirmtak/flows-ui/ui_static.tar.zst (not in git; built by this script, needed before `cargo build`).
#
#   scripts/flows-ui.sh            download the editor from the pinned EdgeLinkd release (checked with SHA256)
#   scripts/flows-ui.sh --bron DIR build it from an EdgeLinkd checkout instead (needs Node.js 22; see docs/FLOWS.md)
#
# The editor (HTML/JS/CSS) is the same for every CPU, so the x86_64 release archive is used for all targets.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSIE=5.0.9
URL="https://github.com/oldrev/edgelinkd/releases/download/v$VERSIE/edgelinkd-dist-x86_64-unknown-linux-gnu-$VERSIE.tar.gz"
SHA256=efdb802cb9283c46da9716434136e9f566435a3d52f74f5383f0face0d6899f2
UIT=crates/skirmtak/flows-ui/ui_static.tar.zst

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$(dirname "$UIT")"

if [ "${1:-}" = --bron ]; then
  src=${2:?"usage: $0 --bron <edgelinkd checkout>"}
  (cd "$src/3rd-party/node-red" && npm ci && npm run build)
  (cd "$src" && EDGELINK_NODE_RED_PREBUILT=1 cargo build --release)
  cp -r "$src/target/ui_static" "$tmp/ui_static"
else
  echo "-- EdgeLinkd $VERSIE editor downloaden"
  curl -fsSL -o "$tmp/el.tar.gz" "$URL"
  echo "$SHA256  $tmp/el.tar.gz" | sha256sum -c --quiet
  tar -C "$tmp" -xzf "$tmp/el.tar.gz" bin/ui_static
  mv "$tmp/bin/ui_static" "$tmp/ui_static"
fi

# reproducible archive: fixed order, owner and time
tar -C "$tmp" --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -cf - ui_static | zstd -19 -T0 -q -f -o "$UIT"
ls -la "$UIT"

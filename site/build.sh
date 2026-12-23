#!/usr/bin/env bash
# Builds the static website for skirmtak.com into site/public/.
# Hand-written pages (index, download) are copied; the guide and the comparison are rendered from docs/*.md with pandoc,
# so the website and the repository never disagree.
set -euo pipefail
cd "$(dirname "$0")"
command -v pandoc >/dev/null || { echo "pandoc not found (e.g. nix shell nixpkgs#pandoc)"; exit 1; }

rm -rf public && mkdir -p public/guide public/compare public/download public/img
cp index.html style.css favicon.svg logo.svg robots.txt sitemap.xml public/
cp download/index.html public/download/
cp img/*.webp public/img/
# roadmap (also at roadmap.skirmtak.com): page + images from docs/img
mkdir -p public/roadmap public/img/roadmap
cp roadmap/index.html public/roadmap/
# idea tree (roadmap.skirmtak.com/tree/): regenerated from docs/idea-tree.json, also refreshes docs/IDEA-TREE.md
(cd .. && python3 scripts/idea-tree.py docs/idea-tree.json --html site/roadmap/tree/index.html --md docs/IDEA-TREE.md --script scripts/idea-tree.py)
mkdir -p public/roadmap/tree && cp roadmap/tree/index.html public/roadmap/tree/
cp ../docs/img/roadmap/*.webp ../docs/img/roadmap/*.svg public/img/roadmap/
for f in lookalike-hand-home.webp concept-vest.webp concept-sketch.webp architecture.svg \
         screen-home.png screen-menu.png screen-pair.png screen-map.png screen-network.png screen-alert.png \
         screen-radio.png screen-link.png screen-ai.png; do cp "../docs/img/field-node/$f" public/img/roadmap/; done

render() { # bron, doel, titel, beschrijving, pad, nl-bron, vlag
  pandoc -f gfm -t html5 --syntax-highlighting=none --lua-filter=links.lua --template=doc.html \
    -M pagetitle="$3" -M description="$4" -M path="$5" -M source="$1" -M nl="$6" -M "$7"=true \
    "../$1" -o "public$5index.html"
}
render docs/GUIDE.md /guide/ "Guide: from download to game day" \
  "Install SkirmTAK, set up teams and phones, and run an airsoft game with ATAK and iTAK." /guide/ docs/nl/HANDLEIDING.md guide
render docs/COMPARISON.md /compare/ "SkirmTAK vs OpenTAKServer vs FreeTAKServer" \
  "An honest, sourced comparison of SkirmTAK, OpenTAKServer, FreeTAKServer, the official TAK Server and goatak, with airsoft in mind." /compare/ docs/nl/VERGELIJKING.md compare

find public -type f | sort

#!/usr/bin/env bash
# Ians proeftuin bijwerken: https://ian.beta.pewpatrol.nl (tweede instantie `skirmtak-ian` op CT 147, naast beta).
# Bouwt de huidige checkout (branch `ian`) en zet de binary op de server via `skirmtak-ian-ontvang` op CT 147
# (Ians SSH-sleutel mag alleen dat; bij een mislukte start gaat de server automatisch terug naar de vorige binary).
#   scripts/deploy-ian.sh              bouwen (tests + webapp + x86_64-musl) en uitrollen
#   scripts/deploy-ian.sh --geen-bouw  alleen de bestaande dist/skirmtak-x86_64 uitrollen
#   scripts/deploy-ian.sh --terug      vorige binary terugzetten
#   scripts/deploy-ian.sh --logs [n]   laatste n logregels (standaard 100)
#   scripts/deploy-ian.sh --opnieuw    alleen Patrick (deck): config en data wissen en opnieuw opzetten
# Poorten: web 8090 (Caddy op hetzner), CoT TLS 28089, Marti 28443, inschrijving 28446, Mumble 28738.
# De NixOS-dienst en de ontvanger staan in de homelab-repo: nix/services/pewpatrol-demo.nix.
set -euo pipefail
cd "$(dirname "$0")/.."
CT=root@10.10.20.147
# deck heeft een gewone root-sleutel, ian alleen de ontvanger (forced command)
if [ "$(id -un)" = deck ]; then ONTVANG="skirmtak-ian-ontvang"; else ONTVANG=""; fi
ontvang() { ssh "$CT" $ONTVANG "$@"; }
case "${1:-}" in
	--terug) ontvang terug; exit ;;
	--logs) ontvang logs "${2:-100}"; exit ;;
	--status) ontvang status; exit ;;
esac
bouw=1 opnieuw=""
for a in "$@"; do
	case "$a" in
		--geen-bouw) bouw=0 ;;
		--opnieuw) [ "$(id -un)" = deck ] || { echo "--opnieuw kan alleen Patrick" >&2; exit 1; }; read -r -p "Alle data van ian.beta.pewpatrol.nl wissen? Typ 'wis': " ok; [ "$ok" = wis ] || exit 1; opnieuw=1 ;;
		*) echo "onbekende optie $a" >&2; exit 1 ;;
	esac
done

if [ "$bouw" = 1 ]; then
	echo "-- bouwen uit $(pwd) ($(git rev-parse --abbrev-ref HEAD) $(git rev-parse --short HEAD)); log /tmp/skirmtak-ian-build.log"
	[ -f crates/skirmtak/flows-ui/ui_static.tar.zst ] || { echo "crates/skirmtak/flows-ui/ui_static.tar.zst ontbreekt (vraag Patrick)" >&2; exit 1; }
	if command -v wasm-bindgen >/dev/null && wasm-bindgen --version | grep -q ' 0.2.129'; then bouw_cmd=(scripts/build.sh --snel)
	else bouw_cmd=(/nix/var/nix/profiles/default/bin/nix --extra-experimental-features 'nix-command flakes' shell nixpkgs#wasm-bindgen-cli_0_2_129 -c scripts/build.sh --snel); fi
	"${bouw_cmd[@]}" >/tmp/skirmtak-ian-build.log 2>&1 || { tail -40 /tmp/skirmtak-ian-build.log; exit 1; }
fi
bin=dist/skirmtak-x86_64
"$bin" --version

versie="$(git rev-parse --short HEAD)$(git diff --quiet HEAD -- crates || echo -lokaal)"
if [ -z "$opnieuw" ]; then
	echo "-- uitrollen $versie naar ian.beta.pewpatrol.nl"
	ontvang installeer "$versie" < "$bin"
	echo "== https://ian.beta.pewpatrol.nl  (TAK: ian.beta.pewpatrol.nl:28089, inschrijven 28446)"
	exit 0
fi

# --opnieuw (alleen deck): alles wissen, config en accounts opnieuw
set -a; . ~/.config/homelab/geheimen.env; set +a
: "${SKIRMTAK_IAN_BETA_IAN:?ontbreekt in geheimen.env}" "${SKIRMTAK_IAN_BETA_PATRICK:?ontbreekt in geheimen.env}"

echo "-- uitrollen naar $CT (skirmtak-ian)"
scp -q "$bin" "$CT:/usr/local/bin/skirmtak-ian.nieuw"
{ printf 'OPNIEUW=%q\nPW_IAN=%q\nPW_PATRICK=%q\nVERSIE=%q\n' "$opnieuw" "$SKIRMTAK_IAN_BETA_IAN" "$SKIRMTAK_IAN_BETA_PATRICK" "$(git rev-parse --short HEAD)"; cat <<'OP'
set -euo pipefail
D=/var/lib/skirmtak-ian
systemctl stop skirmtak-ian 2>/dev/null || true
[ -f /usr/local/bin/skirmtak-ian ] && cp /usr/local/bin/skirmtak-ian /usr/local/bin/skirmtak-ian.vorig
mv /usr/local/bin/skirmtak-ian.nieuw /usr/local/bin/skirmtak-ian
chmod 755 /usr/local/bin/skirmtak-ian
if [ -n "$OPNIEUW" ]; then rm -rf "$D/data" "$D/skirmtak.toml"; fi
mkdir -p "$D"
if [ ! -f "$D/skirmtak.toml" ]; then
	cat > "$D/skirmtak.toml" <<'EOF'
hostname = "ian.beta.pewpatrol.nl"
data_dir = "/var/lib/skirmtak-ian/data"
language = "nl"

[listen]
cot_tcp = "127.0.0.1:28088"
cot_tls = "0.0.0.0:28089"
marti = "0.0.0.0:28443"
enroll = "0.0.0.0:28446"
web = "0.0.0.0:8090"

[web]
naam = "PewPatrol · Ian"
login_hint = "Proeftuin van Ian (branch ian). Niet de echte teamserver: dat is app.pewpatrol.nl."

[[web.fields]]
name = "Balls & Arrows, Lelystad"
lat = 52.52905
lon = 5.5287
zoom = 18.0

[mumble]
listen = "0.0.0.0:28738"
welcome = "Proeftuin van Ian (ian.beta.pewpatrol.nl)."

[mqtt]
prefix = "pewpatrol-ian"
EOF
fi
chown -R skirmtak-ian:skirmtak-ian "$D"
sk() { runuser -u skirmtak-ian -- /usr/local/bin/skirmtak-ian --config "$D/skirmtak.toml" "$@"; }
if ! sk user list 2>/dev/null | grep -q '^ian\b'; then
	echo "-- gebruikers ian en patrick aanmaken (server_admin)"
	sk user add ian --role server_admin --groups '*' --password "$PW_IAN" >/dev/null
	sk user add patrick --role server_admin --groups '*' --password "$PW_PATRICK" >/dev/null
fi
echo "$VERSIE" > "$D/versie"
systemctl start skirmtak-ian
sleep 3
systemctl is-active skirmtak-ian
curl -fsS -o /dev/null -w 'web %{http_code}\n' http://127.0.0.1:8090/
OP
} | ssh "$CT" bash -s
echo "== https://ian.beta.pewpatrol.nl  (TAK: ian.beta.pewpatrol.nl:28089, inschrijven 28446)"

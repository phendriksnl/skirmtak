#!/usr/bin/env bash
# MeshCore-gateway end-to-end: 3 fictieve spelers via één TLS-verbinding, Blauw ontvangt, Rood niet.
#   scripts/meshcore-e2e.sh [pad/naar/skirmtak]  (fictieve accounts, alleen lokaal)
set -euo pipefail
cd "$(dirname "$0")/.."
BIN=${1:-target/debug/skirmtak}
[ -x "$BIN" ] || cargo build -q -p skirmtak
BIN=$(realpath "$BIN")
T=$(mktemp -d /tmp/opencode/skirmtak-meshcore.XXXX)
trap 'kill $PID 2>/dev/null || true; rm -rf "$T"' EXIT
cd "$T"
cat > skirmtak.toml <<EOF
hostname = "localhost"
extra_names = ["127.0.0.1"]
data_dir = "$T/data"
[listen]
cot_tcp = "127.0.0.1:28088"
cot_tls = "127.0.0.1:28089"
marti = "127.0.0.1:28443"
enroll = "127.0.0.1:28446"
web = "127.0.0.1:28080"
[mumble]
enabled = false
[flows]
enabled = false
[[meshcore]]
username = "mc-blauw"
group = "Blauw"
event = "veld1"
EOF
ok() { echo "  ✔ $*"; }
fout() { echo "  ✘ $*"; tail -20 server.log; exit 1; }
"$BIN" user add beheer --role admin --groups Blauw --password 'test-beheer' >/dev/null
"$BIN" user add mc-blauw --groups Blauw --password 'test-gw' >/dev/null
"$BIN" user add india --groups Blauw --password 'test-india' >/dev/null
"$BIN" user add romeo --groups Rood --password 'test-romeo' >/dev/null
RUST_LOG=skirmtak=debug "$BIN" serve >server.log 2>&1 &
PID=$!
for _ in $(seq 50); do curl -sf http://127.0.0.1:28080/api/status >/dev/null && break; sleep 0.2; done
CA=data/ca/ca.pem
for u in mc-blauw india romeo; do
  pw=$(case $u in mc-blauw) echo test-gw;; india) echo test-india;; romeo) echo test-romeo;; esac)
  openssl req -new -newkey rsa:2048 -nodes -keyout $u.key -subj "/CN=$u" -out $u.csr 2>/dev/null
  curl -sf --cacert $CA -u "$u:$pw" -H 'Accept: application/json' -X POST \
    --data-binary "$(grep -v -- ----- $u.csr)" "https://localhost:28446/Marti/api/tls/signClient/v2?clientUid=ANDROID-$u" > $u.json
  python3 -c "import json;d=json.load(open('$u.json'));print('-----BEGIN CERTIFICATE-----\n'+d['signedCert']+'\n-----END CERTIFICATE-----')" > $u.pem
done
ok "drie testcertificaten ingeschreven"
now() { date -u -d "+$1 sec" +%Y-%m-%dT%H:%M:%S.000Z; }
pos() { echo "<event version=\"2.0\" uid=\"VOX-$1\" type=\"a-f-G-U-C\" how=\"m-g\" time=\"$(now 0)\" start=\"$(now 0)\" stale=\"$(now 900)\"><point lat=\"$3\" lon=\"5.5\" hae=\"0\" ce=\"9\" le=\"9\"/><detail><contact callsign=\"$2\"/><__group name=\"Red\" role=\"Team Member\"/><status battery=\"70\"/><takv device=\"MeshCore radio\" platform=\"MeshCore Open TAK\" os=\"LoRa mesh\" version=\"1\"/><remarks>Via MeshCore mesh</remarks></detail></event>"; }
sa() { echo "<event version=\"2.0\" uid=\"ANDROID-$1\" type=\"a-f-G-U-C\" how=\"m-g\" time=\"$(now 0)\" start=\"$(now 0)\" stale=\"$(now 300)\"><point lat=\"52\" lon=\"5\" hae=\"0\" ce=\"9\" le=\"9\"/><detail><contact callsign=\"$1\" endpoint=\"*:-1:stcp\"/><__group name=\"Cyan\" role=\"Team Member\"/></detail></event>"; }
client() { ( sa $1; sleep 5 ) | timeout 7 openssl s_client -quiet -connect 127.0.0.1:28089 -CAfile $CA -cert $1.pem -key $1.key 2>/dev/null > $1.out || true; }
client india & I=$!
client romeo & R=$!
sleep 1
# gateway: drie spelers (A → B → C → A), dubbel en een gericht bericht dat geweigerd moet worden
{ pos 0000000a Alfa 52.30; sleep 0.2; pos 0000000b Bravo 52.31; sleep 0.2; pos 0000000c Charlie 52.32; sleep 1.1
  pos 0000000a Alfa 52.33; sleep 0.2
  echo "<event version=\"2.0\" uid=\"VOX-0000000d\" type=\"b-t-f\" how=\"h-g-i-g-o\" time=\"$(now 0)\" start=\"$(now 0)\" stale=\"$(now 60)\"><point lat=\"0\" lon=\"0\" hae=\"0\" ce=\"0\" le=\"0\"/><detail><__chat chatroom=\"All\"/><marti><dest callsign=\"romeo\"/></marti></detail></event>"
  sleep 1; } | timeout 5 openssl s_client -quiet -connect 127.0.0.1:28089 -CAfile $CA -cert mc-blauw.pem -key mc-blauw.key >/dev/null 2>&1 || true
wait $I $R || true
for k in 0000000a 0000000b 0000000c; do grep -q "MC.veld1.Blauw.$k" india.out || fout "india mist $k"; done
ok "india (Blauw) kreeg alle drie spelers als aparte kaartobjecten"
grep -q 'MC\.' romeo.out && fout "romeo (Rood) zag MeshCore-posities" || ok "romeo (Rood) kreeg niets"
grep -q 'Via MeshCore mesh\|VOX-' india.out && fout "ruwe gateway-XML doorgegeven" || ok "alleen opnieuw opgebouwde CoT doorgegeven"
grep -q '__chat' romeo.out && fout "chat doorgelaten" || ok "chat/gericht bericht geweigerd"
curl -sf -c jar -H 'Content-Type: application/json' -d '{"username":"beheer","password":"test-beheer"}' http://127.0.0.1:28080/api/login >/dev/null
curl -sf -b jar http://127.0.0.1:28080/api/meshcore | python3 -c '
import json,sys; s=json.load(sys.stdin)[0]
assert not s["connected"], s
assert len(s["positions"])==3 and s["accepted"]==4 and s["rejected"]==1, s
print("  ✔ status: 3 spelers, 4 verwerkt, 1 geweigerd, gateway offline na verbreken")'
# heraansluiten + replay naar een nieuwe Blauw-client
client india
[ "$(grep -o 'MC\.veld1\.Blauw\.[0-9a-f]*' india.out | sort -u | wc -l)" = 3 ] && ok "replay: nieuwe Blauw-client krijgt 3 geldige posities" || fout "replay klopt niet"
curl -sf -b jar http://127.0.0.1:28080/api/clients | python3 -c '
import json,sys; assert not any((c.get("uid") or "").startswith(("VOX-","MC.")) for c in json.load(sys.stdin))
print("  ✔ verbindingenlijst koppelt geen spelers-UID aan de gateway")'
# TCP-login met het gatewayaccount moet worden geweigerd
( echo '<auth><cot username="mc-blauw" password="test-gw" uid="x"/></auth>'; sleep 1 ) | timeout 3 nc 127.0.0.1 28088 >/dev/null 2>&1 || true
sleep 0.3; grep -q 'MeshCore gateway mc-blauw must use TLS' server.log && ok "TCP-login met gatewayaccount geweigerd" || fout "TCP-login niet geweigerd"
echo "alles goed"

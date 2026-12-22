#!/usr/bin/env bash
# Rooktest van een echte server op hoge poorten in een tijdelijke map:
# inschrijven (CSR via 8446, zoals ATAK), CoT over TLS met clientcertificaat, routering naar een
# tweede client, Marti-API met certificaat, web-API (login, chat), intrekken -> verbinding geweigerd.
#   scripts/rooktest.sh [pad/naar/skirmtak]
set -euo pipefail
cd "$(dirname "$0")/.."
BIN=${1:-target/debug/skirmtak}
[ -x "$BIN" ] || cargo build -q -p skirmtak
BIN=$(realpath "$BIN")
T=$(mktemp -d /tmp/opencode/skirmtak-rook.XXXX)
trap 'kill $PID 2>/dev/null || true; rm -rf "$T"' EXIT
cd "$T"
cat > skirmtak.toml <<EOF
hostname = "localhost"
extra_names = ["127.0.0.1"]
data_dir = "$T/data"
[listen]
cot_tcp = "127.0.0.1:18088"
cot_tls = "127.0.0.1:18089"
marti = "127.0.0.1:18443"
enroll = "127.0.0.1:18446"
web = "127.0.0.1:18080"
EOF
ok() { echo "  ✔ $*"; }
fout() { echo "  ✘ $*"; exit 1; }

"$BIN" user add beheer --role admin --password 'beheer-geheim' >/dev/null
"$BIN" user add romeo --groups Blauw --password 'romeo-geheim' >/dev/null
"$BIN" user add india --groups Blauw --password 'india-geheim' >/dev/null
RUST_LOG=skirmtak=debug "$BIN" serve >server.log 2>&1 &
PID=$!
for _ in $(seq 50); do curl -sf http://127.0.0.1:18080/api/status >/dev/null && break; sleep 0.2; done
CA=data/ca/ca.pem

echo "inschrijven"
for u in romeo india; do
  openssl req -new -newkey rsa:2048 -nodes -keyout $u.key -subj "/CN=$u" -out $u.csr 2>/dev/null
  code=$(curl -s -o /dev/null -w '%{http_code}' --cacert $CA -u "$u:fout" -X POST --data-binary @$u.csr "https://localhost:18446/Marti/api/tls/signClient/v2?clientUid=ANDROID-$u")
  [ "$code" = 401 ] && ok "fout wachtwoord $u geweigerd" || fout "fout wachtwoord gaf $code"
  curl -sf --cacert $CA -u "$u:$u-geheim" -H 'Accept: application/json' -X POST \
    --data-binary "$(grep -v -- ----- $u.csr)" "https://localhost:18446/Marti/api/tls/signClient/v2?clientUid=ANDROID-$u" > $u.json
  python3 -c "import json,sys;d=json.load(open('$u.json'));print('-----BEGIN CERTIFICATE-----\n'+d['signedCert']+'\n-----END CERTIFICATE-----')" > $u.pem
  openssl verify -CAfile $CA $u.pem >/dev/null && ok "certificaat $u ondertekend door CA"
done
curl -sf --cacert $CA -u romeo:romeo-geheim https://localhost:18446/Marti/api/tls/config | grep -q SkirmTAK && ok "tls/config"

echo "CoT over TLS"
sa() { echo "<event version=\"2.0\" uid=\"ANDROID-$1\" type=\"a-f-G-U-C\" how=\"m-g\" time=\"2026-12-20T10:00:00Z\" start=\"2026-12-20T10:00:00Z\" stale=\"2099-01-01T00:00:00Z\"><point lat=\"52.53\" lon=\"5.52\" hae=\"0\" ce=\"9\" le=\"9\"/><detail><contact callsign=\"$1\" endpoint=\"*:-1:stcp\"/><__group name=\"Cyan\" role=\"Team Member\"/><takv platform=\"ATAK-CIV\" version=\"5.6\" device=\"test\" os=\"34\"/></detail></event>"; }
# india luistert, romeo stuurt
( sa india; sleep 3 ) | timeout 5 openssl s_client -quiet -connect 127.0.0.1:18089 -CAfile $CA -cert india.pem -key india.key 2>/dev/null > india.out &
INDIA=$!
sleep 1
( sa romeo; sleep 1; echo '<event version="2.0" uid="ping-romeo" type="t-x-c-t" how="h-g-i-g-o" time="t" start="t" stale="t"><point lat="0" lon="0" hae="0" ce="0" le="0"/><detail/></event>'; sleep 1 ) \
  | timeout 4 openssl s_client -quiet -connect 127.0.0.1:18089 -CAfile $CA -cert romeo.pem -key romeo.key 2>/dev/null > romeo.out || true
wait $INDIA || true
grep -q 'uid="ANDROID-romeo"' india.out && ok "positie romeo kwam bij india (zelfde groep)" || fout "india kreeg niets: $(cat india.out)"
grep -q 't-x-c-t-r' romeo.out && ok "pong op ping" || fout "geen pong"
grep -q 'uid="ANDROID-india"' romeo.out && ok "romeo kreeg bij verbinden de laatste positie van india (replay)" || fout "geen replay"

echo "zonder certificaat"
out=$(echo x | timeout 3 openssl s_client -quiet -connect 127.0.0.1:18089 -CAfile $CA 2>&1 || true)
echo "$out" | grep -qi 'alert\|error\|certificate required' && ok "8089 weigert zonder clientcertificaat" || fout "8089 zonder cert: $out"

echo "Marti-API met certificaat"
curl -sf --cacert $CA --cert romeo.pem --key romeo.key https://localhost:18443/Marti/api/clientEndPoints | grep -q ANDROID-romeo && ok "clientEndPoints"
curl -sf --cacert $CA --cert romeo.pem --key romeo.key https://localhost:18443/Marti/api/groups/all | grep -q Blauw && ok "groups/all: Blauw"
echo "test-data-package" > dp.zip
url=$(curl -sf --cacert $CA --cert romeo.pem --key romeo.key -F assetfile=@dp.zip "https://localhost:18443/Marti/sync/missionupload?filename=dp.zip&creatorUid=ANDROID-romeo")
hash=${url##*=}
curl -sf --cacert $CA --cert india.pem --key india.key "https://localhost:18443/Marti/sync/content?hash=$hash" | grep -q test-data-package && ok "data package uploaden en ophalen"
curl -sf --cacert $CA --cert india.pem --key india.key "https://localhost:18443/Marti/sync/search" | grep -q dp.zip && ok "sync/search"

echo "web-API"
curl -sf -c jar -H 'Content-Type: application/json' -d '{"username":"beheer","password":"beheer-geheim"}' http://127.0.0.1:18080/api/login >/dev/null && ok "login"
curl -sf -b jar http://127.0.0.1:18080/api/users | grep -q '"romeo"' && ok "gebruikerslijst"
code=$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:18080/api/users); [ "$code" = 401 ] && ok "zonder login 401"
curl -sf -b jar -H 'Content-Type: application/json' -d '{"username":"nieuw","groups":["Rood"]}' http://127.0.0.1:18080/api/users | grep -q quick_connect && ok "gebruiker aanmaken geeft wachtwoord + quick connect"
curl -sf -b jar -o pakket.zip http://127.0.0.1:18080/api/users/romeo/package && python3 -c "import zipfile;n=zipfile.ZipFile('pakket.zip').namelist();assert 'certs/romeo.p12' in n and 'MANIFEST/manifest.xml' in n" && ok "verbindingspakket (.zip)"
TOKEN=$("$BIN" token rooktest 2>/dev/null)
curl -sf -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' -d '{"message":"cease fire","sender":"HQ"}' http://127.0.0.1:18080/ManageChat/postChatToAll >/dev/null && ok "FTS-REST postChatToAll met API-token"

echo "SOS in de tijdelijke testserver"
api=http://127.0.0.1:18080/api
curl -sf -b jar -H 'Content-Type: application/json' -d '{"kind":"Ring The Bell","text":"oefening","lat":52,"lon":5}' "$api/emergency" >/dev/null
id=$(curl -sf -b jar "$api/sos" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert len(v)==1 and not v[0]["bevestigd"]; print(v[0]["id"])')
curl -sf -b jar -X POST "$api/sos/$id/bevestig" >/dev/null
curl -sf -b jar "$api/sos" | python3 -c 'import json,sys; assert json.load(sys.stdin)[0]["bevestigd"]=="beheer"'
ok "SOS bevestigd"

echo "intrekken"
serial=$(curl -sf -b jar http://127.0.0.1:18080/api/certs | python3 -c "import json,sys;print([c['serial'] for c in json.load(sys.stdin) if c['username']=='india' and c['uid']][0])")
curl -sf -b jar -X POST http://127.0.0.1:18080/api/certs/$serial/revoke >/dev/null && ok "certificaat india ingetrokken"
( sa india; sleep 1 ) | timeout 3 openssl s_client -quiet -connect 127.0.0.1:18089 -CAfile $CA -cert india.pem -key india.key >/dev/null 2>&1 || true
sleep 0.3
grep -F "certificate $serial (" server.log | grep -qF 'rejected: unknown, revoked or user inactive' && ok "ingetrokken certificaat geweigerd" || fout "geen weigering voor het ingetrokken testcertificaat in de serverlog"
kill "$PID"
wait "$PID" || true
RUST_LOG=skirmtak=debug "$BIN" serve >herstart.log 2>&1 &
PID=$!
curl --retry 5 --retry-connrefused --retry-delay 1 -sf -c jar -H 'Content-Type: application/json' -d '{"username":"beheer","password":"beheer-geheim"}' "$api/login" >/dev/null
curl -sf -b jar "$api/sos" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert len(v)==1 and v[0]["bevestigd"]=="beheer"'
curl -sf -b jar -X POST "$api/sos/$id/afronden" >/dev/null
test "$(curl -sf -b jar "$api/sos")" = '[]'
ok "SOS na herstart teruggevonden en afgerond"
echo "alles goed"

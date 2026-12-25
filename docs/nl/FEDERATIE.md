*[English](en/FEDERATION.md) · Nederlands*

# Federatie: een veldserver (Flipper One) aan tak.example.org

Dezelfde `skirmtak`-binary draait op het veld als **veldserver**, bijvoorbeeld op een Flipper One of Raspberry Pi met
een wifi-hotspot, SDR (PMR446), LoRa (Meshtastic) en een 5G-modem. De veldserver werkt los, ook zonder internet, en
koppelt zichzelf met één verbinding aan de **centrale server** (tak.example.org).

```
 telefoons ──wifi──┐                                   ┌── telefoons via 4G (ATAK, Mumla)
 SDR / Meshtastic ─┤  veldserver ══ 5G, wss:// ══▶  tak.example.org ── webapp, commandopost, HQ thuis
 drone ──RTMP──────┘  (Flipper One)  één WebSocket     (centraal)
```

## Wat er over de koppeling gaat

| Wat | Richting | Hoe |
|---|---|---|
| Kaart en berichten (CoT): posities, markers, chat, noodmelding | beide | elke kant is voor de ander een hub-client met groep `*`; geen lussen, ook niet met meerdere veldservers |
| Laatste stand | beide | bij elke (her)verbinding |
| Opsparen | veld → centraal | zolang de verbinding weg is: chat, privéberichten, verwijderingen, noodmeldingen (`wachtrij`, standaard 5000); posities gaan mee met de laatste stand |
| Accounts en certificaten | centraal → veld | wachtwoorden (argon2-hash), certificaten, de CA; centraal verwijderde accounts verdwijnen ook op het veld |
| Servercertificaat | centraal → veld | uitgegeven door de centrale CA voor `hostname` + `extra_names` van het veld: centraal gekoppelde telefoons vertrouwen de veldserver zonder iets te wijzigen |
| Spraak (Mumble), ook de PMR-kanalen | beide | de kanalen van het veld staan centraal onder **Veld &lt;naam&gt;**; sprekers verschijnen als `viper@flipper` resp. `patrick@tak.example.org` |
| Video | veld → centraal | streams van het veld staan centraal als `veld-<naam>/<stream>` en worden pas opgehaald als iemand kijkt (tunnel in de koppeling) |

LoRa-posities (Meshtastic) zijn gewone CoT en gaan dus vanzelf mee.

## Instellen

**Centraal (tak.example.org):** maak een API-token voor de veldserver: webapp → 🔑 API → nieuw token, naam bijv.
`flipper` (of `skirmtak token flipper`). Veldservers accepteren staat standaard aan (`[federatie] accepteren = true`);
zonder geldig token kan niemand koppelen. Intrekken = token verwijderen.

**Veldserver (`skirmtak.toml`):**

```toml
hostname = "flipper.local"
extra_names = ["10.42.0.1"]          # IP van de hotspot: komt in het servercertificaat van de centrale CA

[federatie]
upstream = "wss://tak.example.org/api/federatie"
token = "…"                          # API-token van de centrale server
naam = "flipper"
accounts = true                      # accounts, certificaten en servercertificaat van centraal overnemen
wachtrij = 5000
```

Bij de eerste koppeling ontvangt de veldserver het servercertificaat en de CA van de centrale server en **herstart hij
één keer vanzelf** (TLS opnieuw laden). Daarna kunnen centraal gekoppelde telefoons op het veld verbinden met
`10.42.0.1:8089` (SSL), met hun bestaande certificaat. Nieuwe telefoons koppel je centraal (de CA-sleutel blijft daar).

Status: webapp → 📡 Verbindingen → **🔗 Federatie** (verbonden, berichten in/uit, opgespaard, laatste fout).

## Bouwen voor de Flipper One

```sh
cargo zigbuild --release -p skirmtak --target aarch64-unknown-linux-musl   # of scripts/build.sh
# → target/aarch64-unknown-linux-musl/release/skirmtak (statisch, met webapp)
```

Getest: de aarch64-binary (onder qemu) als veldserver tegen een centrale server: koppelen, accounts, CoT en chat in
beide richtingen.

## Techniek

- `GET /api/federatie` (WebSocket, `Authorization: Bearer <API-token>`); het eerste bericht is `hallo` van het veld,
  daarna `welkom`. Tekstframes zijn JSON (`{"t":"cot",…}`, `accounts`, `server_cert`, `kanalen`, `streams`,
  `tunnel_open`, `tunnel_dicht`); binaire frames zijn spraak (`[1][kanaal u32][naamlengte][naam][Opus]`) en tunneldata
  (`[2][id u32][data]`). Onbekende berichten worden genegeerd (oudere en nieuwere versies kunnen samen).
- Lusvrij: binnenkomende CoT wordt gepubliceerd met `from` = de koppeling, en de hub stuurt nooit terug naar de bron.
  Virtuele Mumble-sprekers worden niet doorgegeven. Dubbelingen (zelfde bericht via twee wegen) vallen weg.
- Verbinding weg: de veldserver probeert het opnieuw na 2, 4, 8 … 30 s; de centrale server haalt de spiegel van de
  Mumble-kanalen en de videostreams van dat veld weg.

## iroh (experimenteel, P2P over QUIC)

De release-binaries bevatten [iroh](https://github.com/n0-computer/iroh) (`--features iroh`). Het staat **standaard
uit**; aangezet krijgt de server een vaste Node-ID (`data/iroh.key`, zie `GET /api/iroh` als beheerder) en is hij
bereikbaar over QUIC met NAT-traversal, met de publieke relays van n0 als terugval. Voorlopig starten alleen het
endpoint en gossip; de WebSocket-federatie hierboven blijft de manier waarop servers gegevens uitwisselen.

```toml
[iroh]
enabled = true
listen = "0.0.0.0:11204"         # UDP, ook IPv6 op dezelfde poort; leeg of poort 0 = willekeurige poort
extern_adres = "192.0.2.10:11204"  # optioneel: publiek ip:poort achter een poortdoorsturing
```

Achter een poortdoorsturing: UDP 11204 doorsturen. Zonder doorsturing werkt iroh ook, via hole punching of de relays.

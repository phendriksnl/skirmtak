# Wireshark Lua dissectors voor SkirmTAK

Geen compiler nodig: kopieer de `.lua`-bestanden naar de Wireshark-pluginmap en herstart Wireshark:

- **Linux / macOS:** `~/.local/lib/wireshark/plugins/`
- **Windows:** `%APPDATA%\Wireshark\plugins\`

## Meegeleverd

| Bestand | Poort | Wat het doet |
|---|---|---|
| `skirmtak_cot.lua` | TCP `8088` | Decodeert CoT XML (`uid`, `type` met leesbare naam, `callsign`, `team`, `lat`/`lon`) en herkent TAK Protocol v1 protobuf (`0xBF`) |
| `skirmtak_ingest.lua` | UDP `9100`, TCP `9101` | Decodeert JSON (`key`/`value`) en `key=value` ingest-pakketten; verbergt `token` |

## Overige protocollen (standaard al in Wireshark)

- **MQTT (`1883`/`8883`):** filter met `mqtt.topic contains "skirmtak"`.
- **QUIC (`iroh`):** filter met `quic`.
- **TLS (`8089`, `8443`, `8446`, `8883`):** alleen lokaal debuggen met `SSLKEYLOGFILE` (*nooit* aanzetten op prod!).

**Let op:** deel nooit `.pcap`-bestanden die echte wachtwoorden of API-tokens bevatten.

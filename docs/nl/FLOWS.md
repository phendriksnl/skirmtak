# Flows: zelf koppelingen bouwen (Node-RED-stijl, in SkirmTAK)

> Stand: **proef**, op de branch `flows`. Nog niet in een release. De volledige, Engelse uitleg staat in
> [../FLOWS.md](../FLOWS.md).

SkirmTAK krijgt een ingebouwde flow-engine met editor: [EdgeLink](https://github.com/oldrev/edgelinkd), Node-RED
opnieuw gebouwd in Rust (Apache-2.0). Je sleept blokjes in de browser, drukt op **Deploy**, en de flow draait in de
SkirmTAK-server zelf. Er is geen Node.js, Docker of tweede dienst nodig.

Voorbeelden:

- iemand roept "medic" in ATAK → zwaailicht of sirene aan (HTTP, MQTT, serieel);
- een doel wordt veroverd → scorebord bijwerken, bericht naar Discord, Home Assistant;
- elk kwartier → chat "nog 15 minuten" naar alle telefoons;
- een Meshtastic-tracker gaat buiten de veldgrens → melding in Mumble en ATAK.

## Gebruiken

1. Log in als **beheerder** en open het tabblad **🔀 Flows**. Kijkers zien het niet, want flows kunnen wachtwoorden
   bevatten. Je kunt ook `https://<server>/flows/` openen in een eigen browsertabblad.
2. Gebruik de blokjes **mqtt in / mqtt out** met een broker-blok naar de ingebouwde broker: host `127.0.0.1`, de
   poort uit `[mqtt] listen`, en als gebruiker een beheerdersaccount, of een willekeurige naam met een **API-token**
   als wachtwoord.
3. Druk op **Deploy**. De flows komen in `<data_dir>/flows/flows.json` en draaien meteen.

Topics: zie de tabel in [../FLOWS.md](../FLOWS.md#skirmtak-topics-prefix-skirmtak-see-apimd) en [API.md](API.md).
Getest: een flow stuurt een chat via `skirmtak/cmd/chat`, alle telefoons krijgen hem als GeoChat, en de flow ziet hem
terugkomen op `skirmtak/chat`.

## Goed om te weten

- De meeste standaardblokjes van Node-RED werken: inject, function (JavaScript), switch, change, delay, trigger,
  template, mqtt, http, tcp/udp, websocket, file, exec, csv/json/xml/yaml.
- Blokjes uit npm (`node-red-contrib-…`) werken **niet**: EdgeLink draait blokjes in Rust, niet in Node.js.
- Flows uit een gewone Node-RED hebben soms kleine aanpassingen nodig, zoals getallen in plaats van tekst
  (`"port": 1883`) en id's van 16 hexadecimale tekens. Flows uit de ingebouwde editor werken gewoon.
- Een kapot flows-bestand houdt de TAK-server niet tegen: het wordt opzijgezet als `flows.json.broken-<tijd>`.

## Verder bouwen

Hoe het is ingebouwd, hoe je met een eigen EdgeLink-checkout werkt en de roadmap naar één statische binary: zie
[../FLOWS.md](../FLOWS.md). Overzicht voor het team: <https://roadmap.pewpatrol.nl>.

# Externe hardware-ideeën voor SkirmTAK

> Stand: **idee / brainstorm** (22-12-2026). Allemaal te koppelen via de ingebouwde MQTT-broker (ook TLS 8883),
> Flows (EdgeLink) en de REST/WS-API.

![Conceptimpressie: ESP32 capture point box, airsoft bom-prop met keypad en aftelklok, en een waterdichte Pelicase field-in-a-box](../img/roadmap/hardware-props.webp)

## 1. Spelrekwisieten (ESP32 + MQTT / LoRa)

- **Slimme vlaggen / capture points:** knop voor Blauw/Rood + LED-ring + buzzer. Indrukken → direct over MQTT naar
  SkirmTAK → scorebord, kaart en sirene bij de commandopost gaan mee.
- **Bom-prop met keypad & aftelklok:** code invoeren om te deactiveren, live timer op het wallboard en automatisch
  `ENDEX` of explosie-omroep in ATAK als de tijd op is.
- **Medic- / respawn-station:** NFC-tag of grote knop bij de respawn → telt respawns per team en meldt *"te weinig
  medic/respawns"* bij de spelleiding.
- **Supply crates / QR-intel:** fysieke kist met QR/NFC — scannen ontsluit een marker of missie-aanwijzing op de kaart.

## 2. Sensoren & veiligheid op het veld

- **Bewegings- / laser-tripwire:** ESP32/LoRa-sensor op een pad of bunker → melding *"beweging bij Noord-brug"* naar
  het team dat de sensor plaatste.
- **Weer- & omgevingsstation op het veld:** eigen wind/temperatuur/regen/onweer-sensor (naast Open-Meteo). Bij
  onweer automatisch een waarschuwing naar de spelleiding.
- **Chronograaf-koppeling:** optionele FPS/joule-chrono met USB/BLE bij de poort → direct gekoppeld aan de
  deelnemerslijst van de speeldag.
- **Slimme sirene / zwaailicht / rookpot (via Flows):** relais-module (Shelly/ESPHome) die afgaat bij `CEASE FIRE`,
  `ENDEX` of doelverovering.

## 3. Spelers & voertuigen

- **Helmet- / chest-mounted beacon (BLE / LoRa):** kleine GPS-tracker (zoals T1000-E) of NFC-noodtag op de
  uitrusting voor spelers zonder smartphone.
- **Voertuig- / tank-tracker:** stevige LoRa/4G-box op een voertuig met eigen MIL-STD-2525-icoon en
  *"uitgeschakeld"*-knop.
- **Smartwatch / Wear OS / Garmin-glance:** trilling + kleine pijl naar het doel of `CEASE FIRE` om je pols.
- **LED-matrix / e-ink teambord:** 32×32 LED-paneel of e-ink bord in de safe zone met live score, klok en volgende ronde.

## 4. Commandopost & media

- **Fysieke PTT- / streamdeck-knop:** grote hardware-knoppen voor `START`, `CEASE FIRE`, `ENDEX` en `Mumble HQ`.
- **RTSP-bodycams & drone-uplink:** live naar de commandopost via de ingebouwde MediaMTX (altijd de dronewet volgen).
- **Draagbare field-in-a-box (Pelicase):** CoreMP135 / Pi 5 + 5G-router + batterij + Meshtastic-node + SDR + Wi-Fi AP
  in één waterdichte koffer.

## Eerste fysieke demo-kandidaten

1. **ESP32 capture point** (knop + LED-ring + MQTT).
2. **Shelly-zwaailicht / sirene** aangestuurd via een SkirmTAK Flow.
3. **Pelicase field-in-a-box** (bouwt voort op [CoreMP135](COREMP135.md)).

## 5. 3D-printer & maatwerk-behuizingen

> Stand: **onderzoek**. Er is nog geen printer gekozen.

Voor de embedded en airsoftprojecten staat een eigen 3D-printer op de lijst om uit te zoeken, gericht op
stevige, praktische onderdelen:

- **Bevestigingen op een vest:** houders, clips en klemmen voor losse modules (zoals een LoRa-node, knoppen of kabels).
- **Losse apparaten bundelen in een tas:** frames, inzetbakjes of behuizingen om accu, radio, node en kabels netjes
  bij elkaar te houden.
- **Behuizingen voor embedded projecten:** doosjes op maat voor eigen schakelingen, veldnodes en sensoren.

Aandachtspunten bij de keuze:

- **Materialen:** PLA is prima om pasvormen te testen, maar vervormt snel in warmte en breekt makkelijker. Voor
  veldgebruik zijn PETG, TPU (flexibel/schokdempend) en ABS/ASA (hitte- en UV-bestendig) relevanter.
- **Gesloten kast:** nodig voor ABS/ASA, en houdt stof en tocht weg.
- **Bouwvolume & gebruiksgemak:** groot genoeg voor tasframes en behuizingen, betrouwbaar zonder veel sleutelen.
- **Open vragen:** eerste onderdeel, benodigd bouwvolume, geluid/ventilatie en prijs-kwaliteit.

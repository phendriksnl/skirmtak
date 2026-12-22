# NoModem (ESP32-S3 SDR-LTE): bevindingen voor SkirmTAK

> Onderzoeksnotitie (22-12-2026) over [`jonathanmuller/NoModem`](https://github.com/jonathanmuller/NoModem).
> **Conclusie in één zin:** leuk als *receive-only* 4G-dekkingsscannertje rond een airsoftveld via `POST /api/ingest`,
> maar **niet** bruikbaar of toegestaan als zendende veldverbinding.

## 1. Wat is NoModem?

Een experimenteel project dat de Wi-Fi-radio van een **$5 ESP32-S3** als software-defined radio (SDR) inzet op echte
**LTE-banden** (o.a. Band 1, 3 en 7; dus *niet* op 2,4 GHz):
- **`apps/cell_scan` (receive-only):** geen zendcode aanwezig; luistert naar LTE-broadcasts en geeft band, PCI,
  signaalsterkte, SNR, operator (PLMN) en area code (TAC) terug als JSON-regels.
- **`apps/lte_sockets` / `apps/mhz20` (zenden, testlab):** volledige LTE-stack + **SoftSIM** (`onomondo-uicc`) met
  TCP/UDP-sockets via `lwIP`.

## 2. Wat kunnen we er (later) wél mee voor SkirmTAK?

- **4G-dekkingskaart maken per veld:** loop vóór een speeldag met een ESP32-S3 (+ breedbandantenne) over het terrein,
  stuur de JSON-scanoutput via `POST /api/ingest/<sleutel>` naar SkirmTAK en markeer **dode 4G-zones** — precies de
  plekken waar spelers op **Meshtastic (LoRa)** moeten terugvallen.
- **Privacy-noot:** ruwe `cell_id` + `TAC` onthullen exact de locatie; die gegevens niet publiek publiceren.

## 3. Waarom *niet* voor verbinden / zenden op het veld?

1. **Wettelijk (gelicentieerd spectrum):** zenden gebeurt op **gelicentieerde LTE-frequenties** (Band 1/3/7). Zonder
   toestemming van de operator is dat verboden; de maker ondersteunt zenden uitsluitend in een **afgeschermd of
   gekabeld testlab**.
2. **Technische beperkingen (huidige stand):**
   - **1 cel per build** (met vooraf gegenereerde tabellen per PCI).
   - **MTU 80 bytes** (max. 52 bytes UDP payload).
   - Verbinding valt na **~1 minuut** (of 20 uplink-pakketten) weg en herverbindt.
   - **0,4–2 s** per uplink-pakket en **SoftSIM alleen in RAM** (na reboot opnieuw laden).
3. **Licentie (`AGPL-3.0`):** NoModem gebruikt o.a. `srsRAN 4G` (AGPL-3.0) en `ESPARGOS esp-sdr` (GPL-3.0-or-later).
   We mogen die code **niet** in SkirmTAK (`MIT OR Apache-2.0`) overnemen. Als **los ESP32-kastje** dat alleen JSON
   naar `/api/ingest` stuurt blijft de scheiding schoon.

## 4. Praktische alternatieven voor echte velddata

- **Off-grid op het veld:** **Meshtastic (LoRa)** (ingebouwd in SkirmTAK).
- **Vaste props met mobiele data:** een normale 4G/LTE-M-modem of router met echte SIM.

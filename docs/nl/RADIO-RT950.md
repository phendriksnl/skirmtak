# Radtel RT-950 PRO & custom firmware ideeën

> Stand: **idee / brainstorm** (22-12-2026).

![Conceptimpressie van een robuuste portofoon met kleurenscherm op een luchtfoto: tactisch kompas naar een doel en teamstatus](../img/roadmap/rt950-concept.webp)

De **Radtel RT-950 PRO** heeft een interessante hardware-basis: GPS, APRS, Bluetooth, kleurenscherm,
spectrum-analyzer en brede RX (AM/FM/USB/LSB/CW + 27 MHz).

## Eerlijke wettelijke noot (NL / EU)

- **PMR446 (446 MHz):** zenden mag alleen met een typegoedgekeurde PMR446-portofoon (vaste antenne, max. 0,5 W).
  De RT-950 PRO (10 W, losse antenne) is dat niet — **meeluisteren mag, zenden op PMR446 niet**.
- **27 MHz (CB):** vergunningsvrij alleen binnen EU-limieten (max. 4 W AM/FM, 12 W SSB PEP). **10 W** is op FM/AM
  niet toegestaan.
- **144 / 430 MHz (2m/70cm):** zenden alleen met een **zendamateurlicentie** (N of F).
- **Ontvangen (RX), GPS, Bluetooth-programmering en (met licentie) APRS** zijn wél goede bouwstenen.

## Zonder custom firmware (met SkirmTAK)

1. **APRS-posities → SkirmTAK-kaart:** APRS-bakens (via KISS-TNC/audio-gateway) als speler of back-up-tracker
   naast 4G en LoRa.
2. **Kanaallijst-generator:** per speeldag één kanaalbestand exporteren vanuit SkirmTAK (teamnamen, RX-kanalen,
   CTCSS/DCS-tonen).
3. **Bandcheck / spectrum-analyzer op het veld:** vóór de briefing kijken welke PMR-kanalen rustig zijn.

## Ideeën voor custom firmware

*(Eerst uitzoeken welke MCU/chip in de RT-950 PRO zit en of er een open-source firmware/flasher bestaat.)*

- **SkirmTAK-status & SOS-toets:** sneltoets voor `MEDIC`, `HIT` of `SOS` → compact APRS-/databaken met GPS,
  callsign en teamcode.
- **Tactisch kompas op het kleurenscherm:** afstand en pijlrichting naar een doel (*"Doel B: 140 m NO"*),
  teamgenoten of squad lead.
- **In-game meldingen:** `START`, `CEASE FIRE`, `ENDEX`, `NOG 5 MIN` groot op het scherm, met **stille
  tril-/flitsstand** voor stealth.
- **Team-/rol-profielen:** `Blauw`, `Rood`, `Marshal`, `EHBO` → zet direct kanalen, CTCSS/DCS en schermkleur.
- **Bluetooth-brug naar ATAK / SkirmTAK:** positie en status over BLE, zodat de telefoon veilig in het vest blijft.
- **Batterij- & RSSI-telemetrie:** accupercentage meesturen in het baken voor het *Overzicht*-dashboard.
- **Kanaal-radar / spectrum-waterval:** snel visueel zien op welke kanalen activiteit is tijdens het spel.

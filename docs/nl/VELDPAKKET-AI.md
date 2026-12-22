# Met AI een compleet kaartpakket maken (en een blik op 3D-kaarten)

> Stap-voor-stap handleiding voor teams en veldeigenaren. Voor het bestandsformaat van veldkits zie
> [KAARTEN.md](KAARTEN.md).

## 1. Vandaag al: met AI van een veldkaart naar een SkirmTAK-pakket

Een goed kaartpakket geeft elke speler **dezelfde luchtfoto, spawns, safe zone, doelen en herkenningspunten** —
offline op de telefoon in ATAK/iTAK én in de SkirmTAK-webapp.

### Stap 1 — Bronnen verzamelen
- **Open luchtfoto:** in Nederland heeft PDOK gratis 8 cm-luchtfoto's (SkirmTAK downloadt die zelf per veld).
- **Geprinte veldkaart:** de plattegrond van de organisatie (PNG/JPG/PDF) met namen van gebouwen, forten, bruggen en spawns.
- **Twee à drie vaste ankerpunten:** echte GPS-coördinaten van duidelijke hoeken of gebouwen (bijv. ingang safe zone, noordelijkste hoek, brug).

### Stap 2 — AI laten helpen met een vaste prompt
Upload de geprinte veldkaart (en eventueel een screenshot van de luchtfoto) naar een vision-AI-model en geef een
concrete prompt:

```text
Hier is een plattegrond van een airsoftveld en de luchtfoto.
Bekende ankerpunten (WGS84 lat, lon):
- Safe zone ingang: 52.52950, 5.52780
- Noord-oost hoek:   52.53110, 5.53120

Maak een GeoJSON FeatureCollection met:
- punten (Point) voor alle spawns (soort: "spawn-blauw" / "spawn-rood"), doelen ("object") en safe zone ("safezone")
- een vlak (Polygon) voor de safe zone (soort: "safezone-vlak")
Gebruik korte, duidelijke namen in properties.naam. Geef alleen geldige GeoJSON terug.
```

> **Belangrijk:** controleer de output *altijd* visueel op de kaart. Een AI kan een bunker of spawn makkelijk 5–15 meter
> verkeerd plaatsen — schuif die met de hand recht op de luchtfoto.

### Stap 3 — Inladen in SkirmTAK
1. Zet `veld.toml`, `objecten.geojson` en eventueel de uitgelijnde `overlay.png` in `<data_dir>/velden/<slug>/`.
2. Open in de webapp ***Bestanden → Kaartpakketten***.
3. Klik **`⬇ luchtfoto ophalen (z14-20)`** om de offline MBTiles op de server op te slaan (voortgangsbalk!).
4. Klik **`👁 Bekijk`** om alle objecten in de **Kaartpakket-viewer** te controleren en met **`Op kaart openen`** te checken.
5. Klik **`📲 naar alle telefoons`** (of deel het `.zip`-bestand).

---

## 2. Toekomstmuziek: 3D-kaarten en slimmere AI

Duidelijk gemarkeerd als **ideeën voor later** — nog niet ingebouwd:

### 🧊 Fotorealistisch 3D-veld (Gaussian splatting)
- **Hoe:** vlieg het lege veld in met een drone (altijd volgens de dronewet: RDW-registratie, max. 120 m, niet boven
  mensen, check GoDrone, toestemming terreineigenaar) + een paar lage looprondes met de telefoon tussen obstakels.
- **Softwarekandidaat:** [Brush](https://github.com/ArthurBrussee/brush) (Rust, `wgpu`, Apache-2.0). Trainen vraagt
  een flinke GPU en gebeurt dus één keer thuis — niet op de veldserver.
- **Wat het oplevert:** door het veld vliegen in de browser voor de briefing van nieuwe spelers en marshals, met
  spawns, doelen en replay-sporen als 3D-markers.

### 🛰 Automatische veld-update & briefing-assistent
- **Veranderingen detecteren:** AI vergelijkt twee luchtfoto's of dronevluchten en markeert nieuwe bunkers,
  afzettingen of dichtgegroeide paden.
- **Slimme briefing:** vanuit het veld, de missie en **Open-Meteo** weerdata automatisch een korte briefingtekst +
  *Wallboard*-dia genereren.
- **Audio-samenvatting (Whisper, offline):** radio-uitzendingen uitschrijven en achteraf een korte tijdlijn bij
  *Terugkijken* zetten (inclusief trefwoorden als *"medic"* of *"ENDEX"*).

> **Tip voor veldeigenaren:** houd de dataset van een veld eenvoudig en vrij van persoonsgegevens (geen gezichten
> of kentekens op drone-/briefingfoto's).

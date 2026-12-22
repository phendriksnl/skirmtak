# Overdracht voor volgende sessie (22-12-2026)

> Kort overzicht zodat je na de reset direct verder kunt. Alle code staat op GitHub (behalve de homelab-repo, die
> blijft lokaal).

## Branches in `phendriksnl/skirmtak`

| Branch | Wat staat erop |
|---|---|
| `main` | **Release `v0.1.2` live!** (nieuwe UI Sprint 1 & 2 + ingebouwde Flows + teamkleur-chatfix + website/roadmaps + `NABV.md`). Draait nu op **prod (`app.pewpatrol.nl`, CT 142)** én **demo (`pewpatrol-demo.barfu.nl`, CT 147)**, MQTT/TLS 8883 actief. |
| `flows` | Oudere featurebranch (nu volledig gemerged in `main`). |
| `ui` | Sprint 1 UI (nu volledig gemerged in `main`). |
| `ui-sprint2` | Sprint 2 UI (nu volledig gemerged in `main`). |
| `ui-sprint3` | Gebaseerd op `main` (`69e3c77`) + **interactieve API-explorer** (`crates/skirmtak-ui/src/app/api_docs.rs`, geïnspireerd op `p2000.barfu.nl`, MIT): Tokens, Aan de slag, REST (met live `▶`-knop), Live (WS/SSE), MQTT (TLS 8883), Webhooks (HMAC-SHA256) en FTS-compat. |

## Wat er op branch `ui` is gedaan

Uit `docs/nl/UI-PLAN.md` §7.1 (zonder brekende crate-upgrade naar egui 0.38, dus direct werkend op egui 0.37):

- **U1 — `crates/skirmtak-ui/src/stijl.rs`:**
  - Palet voor donker en licht thema volgens `docs/img/roadmap/ui-refresh.svg` (`#12161a`, `#161c21`, `#1b2228`,
    `#232c33`, `#2e3a42`, accent `#f2a541`, groen `#7fb069`, rood `#e5534b`, blauw `#4aa3df`).
  - `pas_toe(ctx)` stelt beide thema's netjes in (radius, strokes, schaduwen, spacing).
  - Helpers: `stip`, `badge`, `sectie_kop`, `kaartje(randkleur)`, `leesbaar_op`, `smal(ctx)`.
- **U2 — Navigatie & bovenbalk (`crates/skirmtak-ui/src/app.rs`):**
  - Linker zijbalk (`Panel::left("nav")`) met groepen: *Veld*, *Spelers*, *Radio & meer*, *Beheer*, onderaan *Mijn
    account*, inklapknop (`«`/`»`, onthouden in `Voorkeur.nav_compact`), en themakeuze (donker / licht / systeem).
  - Op smalle schermen (`< 640 px`) een horizontaal scrollbare balk zodat mobiel (390 px) niets afkapt.
  - Smalle bovenbalk met `SKIRM` + amber `TAK`, klikbare rode `⚠ N SOS`-badge bij actieve noodmeldingen,
    live-stip, `N online`, kijkersbadge, taalknop en gebruikersnaam.
- **U3 — Commandopost (`commandopost_tab`):**
  - Berichtkaartjes met linkerrand in teamkleur (`kaart::team_kleur`, amber voor HQ, rood voor SOS), kop alleen bij
    nieuwe afzender, monospace tijd, `privé`-badge, lege toestanden.
  - Omroep/alarm en actieve noodmeldingen in nette kaartjes; stapelt op smalle schermen.
- **U8 — Toasts & Modals:**
  - `self.melding` (onderbalk die de layout liet verspringen) vervangen door gestapelde floating toasts rechtsonder
    met voortgangsbalk en sluitknop (`toon_toasts`).
  - `skirmtak-toasts` uitgesloten van `venster_open`, zodat een toast het Flows-iframe niet verbergt.
  - `vraag_venster` en `hernoem_venster` omgezet naar echte `egui::Modal` (gedimde achtergrond, Esc sluit,
    Annuleren-knop).
- **Login & splash:** gecentreerde loginkaart met `SKIRMTAK`-accent (`LayoutJob`); `web/index.html` achtergrond naar `#12161a`;
  `0 online` verborgen tot je ingelogd bent.
- **Kaart & Spelers polish (U4):** afgeronde donkere achtergrond achter kaartlabels (`kaart.rs`), grote `+`/`−` zoomknoppen
  rechtsonder op de kaart, bredere `groepen`-kolom in Spelers en compactere tabel zodat het toevoegformulier direct eronder staat.
- **Stijlfix uit screenshots:** `widgets.active.fg_stroke` teruggezet op `p.tekst`, want egui gebruikt die kleur voor
  `ui.strong()` (anders werden alle tabelkoppen oranje).
- **Flows opmerking:** het iframe lijnt strak uit naast de linkernavigatie (`208×91`, `1180×757`), zonder donkere band.
  De 5 rode "Error loading node"-popups binnenin komen uit EdgeLinkd zelf (`node-red-node-serialport` / `cbor`).
- **i18n:** nieuwe labels toegevoegd in `crates/skirmtak-api/src/i18n/app2.rs`.
- **Opgeruimd:** twee rechtstreekse `self.melding = ...`-regels in `app/team.rs` naar `self.melden(...)`; ongebruikte
  `Tab::naam` verwijderd; deprecation warnings van `egui::Id::new` en `ui.id()` opgelost.

## Wat er al live staat (publiek)

- **https://roadmap.pewpatrol.nl** — NL roadmap (inclusief evenementmodus met kanten, commandopost, telefonie,
  3D-veld met Gaussian splatting, sessievragen).
- **https://roadmap.skirmtak.com** — EN roadmap (ook `https://skirmtak.com/roadmap/`).
- **https://pewpatrol.nl/evenement.html** — pitchpagina voor organisatie (Balls and Arrows), `noindex`, met
  commandopost-foto zonder logo's en drone-handleiding.

## Nieuwe ideeën vastgelegd

- **Telefonie (SIP naast Mumble):** `docs/nl/TELEFONIE.md`, `docs/TELEPHONY.md`, `docs/img/roadmap/telephony.svg`.
  Gebaseerd op `rustpbx` / `rsipstack` (MIT, Rust).
- **ZeroTier + Zenoh:** `docs/nl/ZEROTIER-ZENOH.md`. Eerlijke noot over ZeroTier-licentie (`nonfree/`) en binary-grootte
  van Zenoh (EPL-2.0 OR Apache-2.0).
- **MIL-STD-2525-symbolen:** uitgebreid in `crates/skirmtak-ui/src/kaart.rs::symbool` (infanterie-X, verkenning-streep, pantser-ovaal, mortier-stip, medic-kruis, HQ-staf, drone/UAV).
- **CoreMP135 touchscreen-menu (`crates/skirmtak-lcd/`):** live op `/dev/fb1` (426 KB static ARMv7, 0,74 MB RAM) naast `skirmtak-demo` (11,7 MB RAM).

## Nog te doen / volgende stappen

1. **UI-plan verder afmaken (`docs/nl/UI-PLAN.md` §7.3):**
   - Optioneel eerst de upgrade naar **egui 0.38 + wgpu** (geeft `egui_webview`, `TableStyle`, `egui-phosphor`,
     `walkers 0.68` vectortegels).
   - ~~U4: kaart (mobiel lagenpaneel, zoomknoppen, label-achtergrond)~~ — **klaar op `ui-sprint2`**.
   - ~~U5 (eerste slag): zoeken, sorteren, statusstippen, teambadges en lege toestanden~~ — **klaar op `ui-sprint2`**.
   - ~~U6: zoeken en filterchips in Commandopost~~ — **klaar op `ui-sprint2`**.
   - ~~F3: clustering van velden en spelers (met SOS-badge)~~ — **klaar op `ui-sprint2`**.
   - ~~F7 (basis): `Overzicht`-dashboard met live KPI-kaartjes~~ — **klaar op `ui-sprint2`**.
   - Volgende: U7 (formulieren met "niet opgeslagen"-balk + undo/redo), U10 (drag-and-drop overlay),
     wallboard (`F1`), offline tegels uit veld-MBTiles (`F2`), chat in tabs (`F4`), replay-heatmap (`F5`),
     gastaccounts (`F8`), publieke privacy-kaart (`F9`), **uitgebreidere MIL-STD-2525-symbolen** in `kaart.rs::symbool`
     (basisframes voor vriend/vijand/neutraal/onbekend + infanterie-X bestaan al; medic-kruis, verkenning, armor,
     HQ-vlag, drone en sniper zijn ~60 regels pure Rust vectorvormen).
2. **Flows kleinigheid:** editorheader toont nog "EdgeLinkd" i.p.v. "SkirmTAK Flows" (theme endpoint).
3. **CoreMP135:** 23 MB statische `armv7`-binary is **klaar** (`--no-default-features`). Volgende stap: op het apparaat
   uitproberen via SSH en de optionele `lcd`-feature bouwen met `fb.rs` + `touch.rs` (MIT uit `p2000`).
4. **Roadmaps bijwerken** met de nieuwe kaarten voor ZeroTier/Zenoh en CoreMP135 (als je dat op de publieke sites wilt).

## Bewust NIET gedaan (wacht op akkoord van Patrick)

- Release **v0.1.1** maken en **prod** overzetten op de SkirmTAK-binary (teamrepo pint al `0.1.1`).
- Publieke **MQTT-poort 8883** openzetten.
- **MX-records** voor `skirmtak.com` en `pewpatrol.nl`.
- **Plugins** uploaden naar prod.
- **Homelab-repo** commits blijven lokaal (niet pushen).
- **Licentie-let op:** `p2000` en `vertoon` zijn MIT (code mag over). `kaartpraat` is `UNLICENSED` (niet kopiëren
  zonder eerst een licentie te kiezen, of opnieuw schrijven).

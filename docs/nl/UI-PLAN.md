# UI-inspiratie voor de SkirmTAK-beheerapp: P2000, vertoon en kaartpraat

> Werkplan voor de opgeschoonde webapp. Overzicht voor iedereen: <https://roadmap.skirmtak.com> (Engels) en <https://roadmap.pewpatrol.nl> (Nederlands).

*Onderzoek 22-12-2026 (aangevuld voor het team). Dit document vult [UI-WIDGETS.md](UI-WIDGETS.md) aan; wat daar al staat (crates, Modal, toasts, iconen, TableBuilder) herhaal ik niet.*

> - Hoofdstukken 0-4 gaan over **P2000**.
> - Hoofdstuk 5 gaat over **vertoon**.
> - Hoofdstuk 6 gaat over **kaartpraat** (en kort kaartpraat-heelal).
> - Hoofdstuk 7 is het **gecombineerde eindvoorstel**, gesplitst in UI-patronen en nieuwe functies. Het vervangt §4 als werklijst.

Bron: `p2000/crates/p2000-ui/src/`. Paden hieronder zijn relatief daaraan, tenzij anders vermeld.
Bestanden: `app.rs` (2889 regels), `tabel.rs` (719), `builder.rs` (628), `api_docs.rs` (450), `replay.rs` (234), `geo.rs` (190), `kaartlagen.rs` (125).

## 0. Versies, crates en licentie

- **Zelfde stack als SkirmTAK.** P2000 gebruikt egui/eframe **0.37** en walkers **0.64**, net als SkirmTAK. Code kan dus zonder API-verschillen over.
- Crates (`crates/p2000-ui/Cargo.toml`):
  - `eframe 0.37` (default_fonts, persistence; glow op het web, wgpu op Android)
  - `egui 0.37` met monochrome_emoji_fonts
  - `egui_plot 0.38`
  - `egui_extras 0.37` (image, http)
  - `ewebsock 0.7` (tls)
  - `ehttp 0.7`
  - `walkers 0.64`
  - `earcutr 0.4`
  - `chrono` (wasmbind)
  - `wasm-bindgen =0.2.129` en `web-sys`

  Er zit **geen** externe UI-crate in. Alles is gewone egui met een paar kleine helpers.
- **Licentie:**
  - `LICENSE` is de MIT License, "Copyright (c) 2026 Patrick Hendriks".
  - In alle Cargo.toml's (workspace, p2000-model, p2000-ui en p2000-web) staat `license = "MIT"`.
  - SkirmTAK is `MIT OR Apache-2.0` (`crates/skirmtak-ui/Cargo.toml:4`).
  - MIT-code mag in een MIT/Apache-project, mits de copyrightregel behouden blijft. Omdat de auteur dezelfde is, kan die het ook gewoon opnieuw onder MIT OR Apache-2.0 uitgeven.
  - **Advies:** zet een regel als `// overgenomen uit p2000 (MIT, © 2026 Patrick Hendriks)` boven de overgenomen helpers. Juridisch is meer niet nodig.

## 1. Waarom P2000 er mooi uitziet: de patronen

### 1.1 Compacte bovenbalk (`kopbalk`, app.rs:1263-1349)

De balk staat in `Panel::top("kop")` (app.rs:2671) en gebruikt `ui.horizontal_wrapped`. Op mobiel lopen de onderdelen daardoor vanzelf door naar de volgende regels (zie p2k-mob.png). Van links naar rechts:

1. **Merk en status:**
   - `heading("P2000")`.
   - Daarnaast een getekende **statusstip** `stip()` met "live", "verbinden…" of "offline (fout)". De kleur volgt de WebSocket-status (app.rs:1266-1272).
   - Een `separator()` als scheiding.
2. **Tabs:**
   - Gewone `selectable_value` met **korte tekstnamen zonder emoji** (`TABS`, app.rs:239-247). In de schermafbeelding zie je hoe rustig dat oogt.
   - In de modus Vensters worden dit `toggle_value`s (app.rs:1280-1290).
3. **Knopgroep** (separator ervoor):
   - "🗗 Vensters" en "🗖 Tabbladen" schakelen tussen de twee weergaven.
   - "📺 Wallboard".
   - Een themaknop die rondgaat: 💻 systeem → ☀ licht → 🌙 donker (app.rs:1293-1311).
4. **Contextknop "⚙ Filters":**
   - Alleen zichtbaar op tabs die filters gebruiken (app.rs:1313).
   - Op een breed scherm klapt hij de zijbalk in en uit; op een smal scherm opent hij een zwevend venster (app.rs:1315-1322).
5. **Node-status** helemaal rechts: per ontvanger een stip met naam. De tooltip toont RSSI, accu en aantal berichten (app.rs:1330-1347).

### 1.2 Filterkolom met gekleurde checkboxes (`filters`, app.rs:1351-1513)

- **Vaste zijbalk:** `Panel::left("filters").exact_size(190.0)` met een `ScrollArea` erin (app.rs:2849-2857).
- **Zoekveld:** over de volle breedte, met hint en uitleg-tooltip (app.rs:1353).
- **Gekleurde checkboxes:** het label is `RichText::new(format!("■ {d}")).color(leesbaar(ui, discipline_kleur(d)))` (app.rs:1359). Het vierkantje en de tekst hebben dezelfde kleur als de rand van het kaartje. Voor prioriteit werkt het hetzelfde (app.rs:1371).
- **Lange lijsten** staan in een `CollapsingHeader` met een dynamische kop, bijvoorbeeld "Regio: alle", "Regio: Friesland" of "Regio: 3 gekozen", plus een knop "alle regio's" (app.rs:1379-1417).
- **Opgeslagen filters (presets):** naam invullen en op Bewaar drukken; een ✕ verwijdert er een (app.rs:1424-1455).
- **Debounce:** het filter wordt pas 0,4 s na de laatste wijziging toegepast (`filter_gewijzigd`, app.rs:1510-1512 en 2649-2658).
- **Bewaard in de browser:** het filter gaat via eframe-persistence mee (`save`, app.rs:2725-2748).

### 1.3 Kaartjes met gekleurde linkerrand (`lijst`, app.rs:1644-1793)

- **Frame:** `Frame::new().fill(faint_bg_color).corner_radius(6.0).inner_margin(Margin{left:10,right:8,top:6,bottom:6})` (app.rs:1676-1679), met `ui.set_width(ui.available_width())`.
- **Gekleurde rand:** egui heeft geen "border-left". Daarom tekent P2000 na het frame een balkje van 4 px over de linkerkant van de response-rect, met `CornerRadius{nw:6,sw:6,ne:0,se:0}` (app.rs:1761-1767). Hetzelfde trucje staat nog eens bij "Nu bezig" (app.rs:2252-2257).
- **Opbouw van een kaartje:**
  1. Kopregel in `horizontal_wrapped`: monospace tijd, badges, kleine knoppen (🗺, 🔗 deel) en zwakke metadata (app.rs:1682-1726).
  2. Hoofdtekst op `size(15.0)`. De tekst zelf is het klikdoel (`Label::sense(click)`), zodat de knoppen in de kop los aanklikbaar blijven (app.rs:1729-1735).
  3. Daaronder `.small()` en `.weak()` regels: weer, eenheden (▸) en technische info (app.rs:1736-1759).
- **"Vers"-animatie:** een nieuw item kleurt 30 s lang van `vers_kleur` terug naar normaal (`fill.lerp_to_gamma`, app.rs:1667-1672).
- **Geselecteerd item:** krijgt `selection.bg_fill.gamma_multiply(0.5)` als achtergrond (app.rs:1673-1675).
- **Tussenruimte:** `add_space(4.0)` tussen de kaartjes. Onderaan staat een spinner, "Geen meldingen." of de knop "Meer laden" (app.rs:1768-1777).

### 1.4 Badges en chips (`badge`, app.rs:1074-1081)

- **Opbouw:** een `Frame` met `fill(kleur)`, `corner_radius(4.0)` en `inner_margin(Margin::symmetric(5,1))`, met daarin tekst in `.small().strong()`.
- **Tekstkleur:** zwart of wit, automatisch gekozen op helderheid (r+g+b > 450 → zwart).
- **Variant voor API-methodes:** `endpoint()` (api_docs.rs:383-398).
- **Grote variant op de wallboard:** `RichText::background_color()` (app.rs:2572).
- **Statusstip `stip()`** (app.rs:1068-1072): getekend met `circle_filled`, omdat het teken ● niet in de meegeleverde fonts zit.

### 1.5 Kleuren en thema

- **Kleurfuncties:** `discipline_kleur` en `prio_kleur` (app.rs:37-54) geven één vaste kleur per categorie. Die kleur komt overal terug: badge, linkerrand, checkbox, kaartmarker, staafdiagram.
- **Contrast aangescherpt** in `App::new` (app.rs:441-456):
  - Per thema via `ctx.style_mut_of(Theme::Dark|Light, …)`.
  - Donker: fg_stroke op grijs 235.
  - Licht: tekst op grijs 20, plus eigen panel_fill, window_fill, faint_bg en extreme_bg.
- **Thema bewaren:** de `ThemePreference` wordt bewaard en hersteld (app.rs:457-458 en 2745).
- **`leesbaar_op()`** (app.rs:1038-1055): maakt felle kleuren donkerder in het lichte thema; in het donkere thema blijft de kleur gelijk.
- **Thema-afhankelijke kleuren:** `amber(ui)` (labels, app.rs:1058) en `vers_kleur(ui)` (app.rs:1063).
- **HTML meekleuren:** `html_thema()` (app.rs:1026-1036) zet `data-thema` op `<html>` en past `meta theme-color` aan. Het laadscherm, het belpaneel en de adresbalk van de browser kleuren zo mee (web/index.html:14-24).
- **Fonts en spacing:** alleen de standaardfonts van egui. P2000 stelt geen globale spacing in; het werkt met lokale `add_space(4/6/8/10)`, `item_spacing.x = 3.0` (app.rs:1341) en de vaste margins van de kaartjes.
- **Wat het rustig maakt:**
  - consequent kleurgebruik;
  - tekst in `.small().weak()` voor bijzaken;
  - monospace voor tijden;
  - een iets grotere hoofdtekst.

### 1.6 Zwevend lagenpaneel op de kaart (`kaart`, app.rs:1868-2037)

- **Lagen als walkers-plugins:**
  - `Grenzen` (kaartlagen.rs:53-104): vlakken via earcut, met `nadruk` voor regio's uit het filter.
  - `Posten`: gestreepte lijnen (app.rs:1085-1100).
  - `Helis`: ruit met koerslijn en een label op een zwarte, half doorzichtige achtergrond (app.rs:1103-1128).
  - `Warmtekaart`: gaussian-veld op lage resolutie als textuur met LINEAR-schaling (app.rs:1173-1228).
  - `Markers`: hover, klik naar het dichtstbijzijnde punt, en de geselecteerde marker bovenop (app.rs:1230-1260).
  - Tweede tegellaag (buienradar) via `map.with_layer(r, 0.7)` (app.rs:1928-1932).
- **Lagenpaneel:**
  - Gebouwd als `Area::new(..).fixed_pos(rect.left_top()+vec2(8,32))` met `Frame::popup(style).inner_margin(6)` (app.rs:1946-1978).
  - Elke rij is een `horizontal` met een label in `.small()` en `selectable_value`s ("Kaart: live|replay", "Grenzen: geen|regio's|provincies"), plus checkboxes met emoji voor heli, warmtekaart en buienradar.
  - Bronvermelding als zwakke hyperlink.
- **Info-label linksboven:** `ui.put(rect, Label::new(..).background_color(extreme_bg))` (app.rs:1991-1998).
- **Detailvenster rechtsboven:** `Window::anchor(RIGHT_TOP, (-8,8)).collapsible(false).resizable(false)`; de titel heeft de kleur van de discipline (app.rs:2007-2036).
- **Replaybalk onderaan:**
  - Een gecentreerde `Area` die meeschaalt met `clamp(280,720)` (app.rs:1979-1989).
  - De inhoud staat in `replay.rs:140-210`: dagkiezer ◀ ▶, afspelen/pauze, snelheid en een tijdslider over de volle breedte.

### 1.7 Zwevende bel en notificaties

- **De 🔔 is HTML, geen egui.** `#belknop` in `web/index.html:28-30` en `:52` is een ronde knop van 48 px met `position:fixed`, rechtsonder, blauw (#2b6cff), rood als hij aan staat (`.aan`), met schaduw. Hij opent een HTML-paneel voor web-push (web/index.html:53-75 en 222-310).
- **In egui is er alleen de Android-variant:** "🔔 Push" als `toggle_value`, die een `Window` opent (app.rs:1325-1328 en 2686-2698).
- **Toast:** `Area::anchor(CENTER_BOTTOM, (0,-40))` met `Frame::popup` en een timer van 3,5 s (app.rs:2708-2722). Het is een eenvoudig toast-patroon zonder crate.

### 1.8 Wallboard-modus (`wallboard_scherm`, app.rs:2314-2588)

- **Activeren:**
  - De vlag `self.wallboard` vervangt de hele UI. `ui()` stopt vroeg (app.rs:2663-2666).
  - Starten kan ook via de URL-hash `#wallboard` (app.rs:475).
- **Bovenbalk:**
  - Klok in 40 pt met de datum in zwakke tekst ernaast.
  - Een stip met "P2000 live" in 22 pt en de teller "🔴 N nu bezig".
  - Rechts, via `right_to_left`, grote icoonknoppen: ✕ sluiten, ⛶ fullscreen (JS), ⚙ feeds, 🔎 filter en 📺 stream (app.rs:2328-2386).
- **Indeling:**
  - Bij een breedte boven 900 px komt de kaart rechts op 42 % van de breedte, in `Panel::right` (app.rs:2521-2526).
  - Een nieuwsticker onderaan in `Panel::bottom` wisselt elke N s (app.rs:2527-2556).
  - In het midden staan grote kaartjes: tijd in 22 pt, tekst in 24 pt (app.rs:2557-2587).
- **Verversen:** `request_repaint_after(1s)` houdt klok en ticker bij; elke 20 s worden de gegevens opnieuw opgehaald.

### 1.9 Vensters: meerdere losse vensters (app.rs:249-254, 2796-2842)

- `enum Weergave { Tabbladen, Vensters }`.
- In de modus Vensters wordt elke tab een `egui::Window` met `default_size` en `default_pos` per tab. Daarmee krijg je een slimme beginindeling: meldingen links, tabel en kaart rechts onder elkaar. Daarna onthoudt egui waar je de vensters neerzet.
- Vensters met filters krijgen een ingeklapte `CollapsingHeader("Filters")`.
- De keuze welke vensters open staan wordt bewaard. Ook de URL-hash `#vensters,tabel,kaart` werkt (app.rs:473-490).
- Het werkt omdat elk scherm een `fn x(&mut self, ui)` is, die via `inhoud(ui, tab)` zowel in een tab als in een venster kan draaien (app.rs:2765-2794).

### 1.10 Query Builder en statistiek

- **Query Builder** (builder.rs:167-251):
  - Werkbalk in `horizontal_wrapped` met "▶ Uitvoeren" (Ctrl+Enter), het menu Voorbeelden, het menu "Opgeslagen (n)", een naamveld, 💾 en ↺.
  - Daaronder drie `CollapsingHeader`s: Filter, Resultaat en Exporteren.
  - De filtergroepen zijn recursief en hebben regels (`groep_ui` en `regel_ui`, builder.rs:504-628).
  - Een tweede modus is ruwe SurrealQL, te kiezen met `selectable_value` (app.rs:2774-2789).
- **Statistiek** (app.rs:2039-2180):
  - Een periodekeuze met `selectable_label`s.
  - Een groot totaal als heading.
  - Een `Grid` met label, `ProgressBar` in de kleur van de discipline en het aantal. Dat is een goedkoop staafdiagram (app.rs:2063-2075).
  - Klikbare `ui.link` per regio en per soort zet het filter en springt naar de lijst (app.rs:2084 en 2170-2179).
  - Een `egui_plot` BarChart met zoom, drag en scroll uit (app.rs:2117-2125).
  - Een zelfgetekende heatmap dag × uur met een tooltip op de cel onder de muis (app.rs:2127-2168).
- **"Nu bezig"** (app.rs:2182-2272): kaartjes met de badge "GROTE INZET" en een rode achtergrond. Grote items staan bovenaan.
- **Tabel** (tabel.rs:220-450):
  - Een statusstip en het aantal rijen.
  - Een menu "Kolommen" met checkboxes; een minimum van één kolom is afgedwongen (tabel.rs:244-254).
  - Sorteren in `volgorde()` (tabel.rs:300-322).
- **API-docs:** `kaart()` is een sectiekaart met rand, `corner_radius(10)`, `inner_margin(12)` en een amberkleurige titel (api_docs.rs:365-381). Daarbij horen `code()` (codeblok met 📋) en `endpoint()`.

### 1.11 Mobiele layout

- **Eén breakpoint:** `smal(ctx)` geeft true onder 600 px (app.rs:912-915). Daarnaast zijn er lokale breedtechecks: kaart naast de lijst vanaf 1100 px (app.rs:2846 en 2872-2876), wallboard-kaart vanaf 900 px (app.rs:2325).
- **Op smal:**
  - De filters zitten achter een knop in een `Window` van bijna schermbreed (app.rs:2858-2870).
  - De bovenbalk loopt door via `horizontal_wrapped`.
  - De kaartjes blijven hetzelfde en worden vanzelf hoger.
- **Zelfde code op Android:** dezelfde crate draait als native Android-app (lib.rs:19 `android_main`, features wgpu en android).

### 1.12 Live-updates

- **Verbinding:** `enum Verbinding { Bezig, Open, Weg(retry_tijd, fout) }` (app.rs:256-264) met `ewebsock::connect_with_wakeup(url, .., move || ctx.request_repaint())` (app.rs:1002-1009). Na een fout wordt opnieuw verbonden op een tijdstip (`Weg(wanneer)`, `verwerk` app.rs:~773-790).
- **Antwoorden van HTTP en WebSocket:** gaan via `enum Inbox` over een `mpsc::channel` (app.rs:178), met de generieke helper `haal<T>()` (app.rs:621-640). SkirmTAK doet hetzelfde met `Msg` en `net.rs`.
- **Live tabel:** de tabel heeft een eigen WebSocket per WHERE en verbindt opnieuw als het filter verandert (tabel.rs:220-229).
- **Diep-links:** de URL-hash is een router: `#tabel`, `#vensters,…`, `#friesland`, `#builder=…`, plus een `hashchange`-listener (app.rs:850-910).

## 2. Herbruikbare helpers (kopiëren of aanpassen)

| Helper | Waar | Voor SkirmTAK |
|---|---|---|
| `badge(ui, tekst, kleur)` | app.rs:1074-1081 | Team, rol (medic/TL), status, prioriteit, "privé", "SOS" |
| `stip(ui, kleur)` | app.rs:1068-1072 | online/offline in Spelers, Verbindingen, Mesh en de statusbalk |
| Kaartje met linkerrand (Frame + `rect_filled` van 4 px) | app.rs:1676-1767 | Commandopost-berichten, meldingen, SOS. Maak er `fn kaartje(ui, rand: Color32, fill, inhoud) -> Response` van |
| Sectiekaart `kaart(ui, titel, inhoud)` | api_docs.rs:365-381 | Dashboard-tegels in Overzicht, secties in Instellingen en API |
| `code(ui, tekst)` en `endpoint(ui, methode, pad)` | api_docs.rs:383-413 | De API-tab van SkirmTAK |
| `leesbaar_op(donker, kleur)` | app.rs:1044-1055 | Teamkleuren (wit/geel) leesbaar houden als er ooit een licht thema komt |
| `style_mut_of(Theme::…)` voor contrast | app.rs:441-456 | Thema-setup. SkirmTAK zet nu alleen `set_theme(Dark)` (skirmtak-ui/src/app.rs:334) |
| `html_thema(donker)` | app.rs:1026-1036 | Laadscherm en `theme-color` meekleuren |
| `smal(ctx)` | app.rs:912-915 | Breakpoint voor de spelersweergave en de navigatie |
| `vers`-fade (`lerp_to_gamma`) | app.rs:1667-1672 | Nieuw Commandopost-bericht of nieuwe SOS laten oplichten |
| Toast via `Area` | app.rs:2708-2722 | Tijdelijk, tot egui-notify er is (zie UI-WIDGETS.md §3) |
| `Verbinding` + `connect_with_wakeup` | app.rs:256-264, 1002-1009 | Alleen als patroon voor de statusstip; SkirmTAK heeft al eigen live-code (`verbind_live`, skirmtak-ui/src/app.rs:508) |
| Plugins `Markers`, `Posten`, `Helis` | app.rs:1085-1260 | Hit-test voor klikken, "geselecteerde bovenop", label op een donkere achtergrond voor spelernamen; gestreepte lijn voor "speler → doel" |
| `Grenzen` met earcut | kaartlagen.rs | Speelveldvlakken en sectoren gevuld met namen (`velden.rs`); `kleur(i)` met gulden-snedestappen voor teamkleuren |
| `Warmtekaart` | app.rs:1139-1228 | Terugkijken: waar is het meest gelopen of gevochten |
| Replaybalk | replay.rs:140-221 | `app/terug.rs` (dagkiezer, ▶/⏸, snelheid, slider over de volle breedte, ticker) |
| Kolommenmenu en sorteren | tabel.rs:244-254, 300-322 | Spelers- en Verbindingen-tabel |
| Opgeslagen filters | app.rs:1424-1455 | Filters in Commandopost en terugkijken ("alleen Blauw", "alleen SOS") |

Let op: SkirmTAK zet teksten via `t()`/`tf()` (i18n NL/EN). P2000 heeft vaste Nederlandse teksten. Elke overgenomen tekst moet dus door `t()`.

## 3. Licentie (samengevat)

- P2000 is **MIT** (LICENSE en Cargo.toml), © 2026 Patrick Hendriks.
- Overnemen in SkirmTAK (MIT OR Apache-2.0) mag. De MIT-voorwaarde is dat de copyrightvermelding behouden blijft.
- Omdat de auteur dezelfde is, kan de code ook zonder vermelding opnieuw onder MIT OR Apache-2.0 worden uitgegeven. Een bronregel in het commentaar is wel netjes en maakt duidelijk waar de code vandaan komt.

## 4. Voorstel: 9 patronen 1-op-1 naar SkirmTAK

Uitgangspunt is het donkere thema (mockup `docs/img/roadmap/ui-refresh.svg`: achtergrond #12161a, vlakken #1b2228, accent amber #f2a541). Een licht thema is optioneel, via `ThemePreference`.

1. **Thema-module `ui_stijl.rs`** (nieuw):
   - `badge`, `stip`, `kaartje(rand)`, `sectie(titel)` en `leesbaar_op`.
   - `zet_stijl(ctx)` met `style_mut_of(Theme::Dark)`: tekst op grijs 235, `panel_fill` ≈ #12161a, `faint_bg` ≈ #1b2228, `window_fill` ≈ #161c21 en selection/hyperlink in amber.
   - Aanroepen vanuit `App::new` (skirmtak-ui/src/app.rs:334).
   - Moeite ½ dag. Dit is de basis voor alle punten hieronder.
2. **Bovenbalk in P2000-stijl** (naast de linkernavigatie uit UI-WIDGETS.md §5.3):
   - Inhoud: `SKIRMTAK`, een **stip met live/verbinden/offline**, de naam van het veld, de teller "● 24 online", een rode **badge "⚠ 1 SOS"**, de stippen voor mesh en voice met tooltip, een themaknop (optioneel), de knop "📺 Wallboard" en account ▾.
   - Gebruik `horizontal_wrapped`, zodat de balk op mobiel doorloopt.
   - Vervangt `statusbalk` (app.rs:429) en de workaround rond app.rs:~2536.
3. **Commandopost-berichten als kaartjes met teamkleur-rand:**
   - In `commandopost_tab` (app.rs:1507-1524) wordt nu elk bericht één `horizontal_wrapped`-regel.
   - Wordt: een kaartje met de rand in `team_kleur(team van de afzender)` (kaart.rs:40).
   - Kopregel: monospace tijd, afzender in strong, badges voor "→ groep/iedereen" en "privé" (amber), en een knop 🗺 die naar de positie van de speler springt.
   - De berichttekst op `size(15)`, met de vers-fade bij nieuwe berichten.
   - SOS/alarm-meldingen in de omroepkolom krijgen een rode achtergrond en de badge "SOS", net als "GROTE INZET" (P2000 app.rs:2205-2219).
4. **Filterkolom links in Commandopost en Terugkijken:**
   - `Panel::left(190)` met zoeken, **checkboxes in teamkleur** ("■ Blauw", "■ Rood", …), soort (chat/omroep/SOS/marker), een `CollapsingHeader` "Groep: alle / 2 gekozen" en opgeslagen filters.
   - Op smal scherm een knop "⚙ Filters" die een `Window` opent.
   - Ook bruikbaar in `app/terug.rs` om het afspelen te filteren.
5. **Kaart met één zwevend lagenpaneel:**
   - Breid het bestaande `Area` "kaartknoppen" (app.rs:917) uit tot het P2000-paneel: rijen met een `.small()` label en `selectable_value`s.
   - Rijen: "Kaart: live | terugkijken", "Lagen: velden · sporen · markers · mesh-nodes", "Teams: alle/Blauw/Rood".
   - Het detailvenster rechtsboven wordt een `Window::anchor(RIGHT_TOP)` met de titel in teamkleur.
   - Spelerlabels krijgen een donkere, half doorzichtige achtergrond (zoals `Helis`).
   - De klik-hit-test komt uit `Markers` (app.rs:1235-1259). Sectoren worden gevulde vlakken via earcut (`kaartlagen.rs`).
6. **Spelers-tabel:**
   - Een `stip` voor online/offline, een `badge` in teamkleur en een `badge` voor de rol.
   - Een menu "Kolommen" (tabel.rs:244) en sorteren op een klik op de kop (tabel.rs:300).
   - Combineer dit met `TableBuilder` (UI-WIDGETS.md §5.5).
7. **Overzicht/dashboard:**
   - Een rij **sectiekaarten** (`kaart()` uit api_docs.rs:365) met een amberkleurige titel en een groot getal: Online (per team als ProgressBar-staafjes in teamkleur, zoals statistiek app.rs:2063-2075), Noodmeldingen, Mesh, PMR/Voice.
   - Daaronder de laatste vijf Commandopost-kaartjes en een kleine kaart.
   - Klikbare `ui.link` springt naar een tab met filter, zoals app.rs:2170-2179.
8. **Wallboard voor de commandopost op een groot scherm:**
   - Het patroon van `wallboard_scherm` (app.rs:2314-2588) bijna 1-op-1 overnemen.
   - Bovenbalk: klok in 40 pt, speltijd of resterende tijd, "● 24 online", "⚠ SOS"-teller, en de knoppen ✕ en ⛶.
   - Rechts op 42 % de kaart (zonder bediening), in het midden grote berichtkaartjes (tekst 22-24 pt) met teamrand.
   - Onderaan een ticker met de stand per team en de laatste omroep.
   - Starten via `#wallboard`, zodat een tv of Chromecast-browser er direct op opent.
   - Alleen-lezen, dus ook geschikt voor een kijkaccount (👁 kijken, app.rs:441).
9. **Notificatiebel:**
   - Een ronde zwevende knop rechtsonder (`Area::anchor(RIGHT_BOTTOM,(-14,-14))`, cirkel van 48 px via de painter, blauw en rood bij ongelezen). Hier kan egui het zelf, in plaats van HTML zoals in P2000.
   - Klik opent een paneel met de laatste SOS-meldingen, omroepen en verbindingsfouten, plus een teller.
   - Combineer dit met toasts. Het geluid of de spraak bij een SOS kan via een JS-brug zoals `p2000Alarm` (app.rs:960).

Extra's als er tijd is:
- **Mobiele weergave voor spelers:** onder 600 px alleen kaartjes, de filters achter "⚙ Filters" en een bovenbalk die doorloopt. De kaart dan schermvullend (`CentralPanel::frame(NONE)`, app.rs:2882).
- **Vensters-modus** (app.rs:2796-2842): interessant voor de commandopost op een laptop (Kaart, Commandopost en Spelers naast elkaar). Het is goedkoper dan egui_tiles, omdat de tab-functies al `fn(&mut self, ui)` zijn.
- **URL-hash-router** (app.rs:850-910) voor deelbare links zoals `#commandopost` en `#wallboard`.

**Volgorde:** eerst 1 (stijlmodule), dan 3 en 2 (meest zichtbaar), dan 5, 6, 4 en 7, en als laatste 8 en 9 (nieuwe schermen).

---

## 5. vertoon (narrowcasting-editor)

**Bron:** `vertoon`. Paden hieronder zijn relatief aan `crates/vertoon-editor/src/`, tenzij anders vermeld.

**Gelezen:**
- `app.rs` (982 regels), `canvas.rs` (482), `paneel.rs` (437), `beheer.rs` (673), `teken.rs`, `fonts.rs` en `net.rs`;
- `vertoon-model/src/sjabloon.rs`;
- `docs/ONTWERP.md` en de README.

**Zelf gezien:**
- de screenshot `docs/img/speler-links.png`;
- de huidige SkirmTAK-UI op de testserver, als baas. De tabbalk loopt daar al over twee regels.

De editor zelf heb ik niet live gezien, want die vraagt een wachtwoord.

### 5.0 Versies, crates en licentie

- **Versies en crates:**
  - De editor gebruikt **eframe/egui 0.37** (glow, persistence) en **egui_extras 0.37** (http, image) (`crates/vertoon-editor/Cargo.toml:13-15`). Dat is weer gelijk aan SkirmTAK.
  - Daarnaast `ehttp`, `ewebsock`, `web-sys` en `wasm-bindgen`.
  - De server gebruikt actix-web.
  - Er zit geen extra UI-crate in.
- **Datamodel:** `vertoon-model` hangt alleen van serde af en compileert zowel native als naar wasm.
- **Licentie:**
  - Er is **geen LICENSE-bestand**.
  - Wel staat er `license = "MIT"` in de workspace (`Cargo.toml:14`), en de README zegt "MIT (volgens `Cargo.toml`)". De auteur is dezelfde.
  - Overnemen in SkirmTAK (MIT OR Apache-2.0) mag. Voeg wel een bronregel toe, en zet bij vertoon zelf een LICENSE-bestand neer.
  - De meegeleverde font **Inter** (`fonts/`) is OFL. Die mag ook mee, mits `OFL.txt` meegaat.

### 5.1 UI-patronen

**Lint met twee rijen** (`lint`, app.rs:748-870):
- **Rij 1:** merk "vertoon" (strong, 18 pt, lichtblauw) met een projectnaamveld, dan 💾 Opslaan, ⟲ Ongedaan en ⟳ Opnieuw (`add_enabled` met tooltip en sneltoets).
  - Daarna de modi als `selectable_value`: Ontwerp, Playlists, Wanden & schermen, Media en Live.
  - Rechts, via `right_to_left`, de status: "verbonden" (groen), "niet opgeslagen" (amber), een spinner met het aantal uploads, en een tijdelijke melding.
- **Rij 2:** alleen in de modus Ontwerp. Een `horizontal_wrapped` met knopgroepen, elk met een zwak label ervoor en `separator`s ertussen:
  - Invoegen;
  - Uitlijnen ⬅ ↔ ➡ ⬆ ↕ ⬇;
  - Verdeel ↔ ↕;
  - Schikken ⏫ 🔼 🔽 ⏬;
  - Zoom: Passend, 100 %, −, %, +;
  - checkboxes voor Hulplijnen, Raster (met een `DragValue` voor de px), Wandindeling en Afspelen.
- Knoppen die op dat moment niet kunnen, staan uitgeschakeld via `add_enabled` (bijvoorbeeld "n ≥ 3" voor Verdelen). Er zijn geen foutmeldingen nodig.

**Indeling Ontwerp** (app.rs:951-981):
- Links `Panel::left("diastrook")`, rechts `Panel::right("eigenschappen")`. Beide zijn resizable met een minimumbreedte.
- In het midden het canvas, met `Frame::NONE`.
- Zonder pagina staat er één grote knop in het midden: "➕ Eerste pagina maken". Dat is een goede lege toestand.

**Canvas met sleepbare en resizebare vakken** (`canvas.rs`, één `Canvas::toon()`):
- **Eén grote interactierect:** `allocate_exact_size(.., Sense::click_and_drag())`. Er is geen widget per vak; hit-tests gebeuren zelf.
  - `raak()` vindt het bovenste zichtbare element (canvas.rs:110-117).
  - `greep_bij()` vindt een handgreep binnen 7 px (canvas.rs:100-107).
- **Sleeptoestand:** `enum Sleep { Geen, Verplaats{start, orig}, Schaal{id, greep, orig, start}, Lasso{start, basis} }` (canvas.rs:17-22).
  - Bij de start van een drag kiest de code: greep → schalen, element → verplaatsen (Shift = toevoegen aan de selectie), leeg → lasso (canvas.rs:257-278).
  - Altijd vanuit de *originele* rects plus de delta. Daardoor stapelen afrondingsfouten niet op.
- **8 handgrepen:** `GREPEN` als (−1|0|1, −1|0|1), met de bijpassende cursor via `greep_cursor()` (canvas.rs:15 en 76-97).
  - Shift op een hoekgreep behoudt de verhouding.
  - Een minimummaat van 1 px.
  - Tijdens het slepen staat er een maatlabel "b × h" of "x y" bij de muis (canvas.rs:315-316 en 385-386).
- **Slim snappen:**
  - `doelen()` geeft de randen en middens van de pagina en van de andere elementen (canvas.rs:120-130).
  - `snap()` kiest de kleinste correctie binnen 6 px gedeeld door de schaal (canvas.rs:133-144).
  - `raakt()` levert de magenta hulplijnen die getekend worden (canvas.rs:147-151).
  - Er is een optioneel raster. Alt schakelt snappen tijdelijk uit.
  - De snapfuncties zijn unit-getest (canvas.rs:469-481).
- **Zoom en pan:**
  - Ctrl+wiel of knijpen zoomt rond de muis; het wiel of de middelste knop schuift (canvas.rs:176-200).
  - `zoom: Option<f32>`, waarbij `None` "passend" betekent.
  - `Weergave { oorsprong, schaal }` met `punt`, `rect` en `terug` rekent tussen model en scherm (teken.rs:14-30).
- **Uiterlijk:**
  - Een donker werkvlak (grijs 38) met een slagschaduw onder de pagina (canvas.rs:208-210).
  - Hover geeft een dunne blauwe rand, selectie een rand van 1,5 px met witte handgrepen van 8 px (canvas.rs:439-456).
  - Een overlay "Wandindeling" met gestreepte gele schermgrenzen en namen (canvas.rs:229-240).
- **Wanden-editor** (beheer.rs:259-303): de viewports zijn nog eenvoudiger. Ze gebruiken `ui.interact(rect, id, Sense::drag())` per vak met `drag_delta()/schaal`, en elk scherm heeft een eigen kleur (`SCHERMKLEUREN`, beheer.rs:25-32).

**Eigenschappenpaneel** (paneel.rs:104-160 en 239-437):
- **Contextafhankelijk:**
  - 0 geselecteerd → eigenschappen van de pagina;
  - 1 → eigenschappen van het element;
  - n → "n elementen" met een gezamenlijke dekking en "alles tonen/verbergen".
- **Opbouw:**
  - Altijd een `Grid::new(..).num_columns(2).spacing([8,6])` met label | veld.
  - `DragValue` met `.prefix("x ")` of `.suffix(" px")` en een range.
  - `selectable_value`-rijen als segmentknop (Links/Midden/Rechts, Vullen/Passen/Rekken met tooltip).
  - Een `kleurknop()` die alleen terugschrijft bij een echte wijziging (paneel.rs:16-25).
  - Snelkeuzeknoppen voor klokformaten (paneel.rs:~290).
- **Lagenlijst** (paneel.rs:161-190): bovenste laag eerst. Een oogje 👁 schakelt zichtbaar/onzichtbaar; `selectable_label` met icoon en naam, Shift om toe te voegen.
- **Diastrook** (paneel.rs:40-99): miniaturen getekend met dezelfde `teken::pagina()` als het canvas. De actieve pagina heeft een accentrand van 2,5 px; bij hover wordt de rand lichter.
- **`tweekoloms()`** (beheer.rs:34-47): een lijst links op vaste breedte en een detail rechts in een `ScrollArea`. Wordt gebruikt voor Playlists en Wanden.

**Undo/redo op basis van snapshots** (app.rs:50-62 en 192-287):
- `vastgelegd: Project`, `ongedaan: Vec<Project>` en `opnieuw: Vec<Project>`, met een maximum van 200 stappen.
- `leg_vast()` draait aan het eind van elk frame. Als het project veranderd is, **geen muisknop ingedrukt is, het canvas niet sleept en er niet getypt wordt**, wordt de vorige toestand één stap.
  - Eén sleepbeweging of één getypt woord is zo precies één undo-stap.
  - Er is geen command-patroon nodig. Elke UI-code mag het model direct muteren.
- `ongedaan_maken()` herstelt eerst de nog niet vastgelegde wijziging en popt daarna. `herstel_selectie()` houdt pagina en selectie geldig.
- Dit werkt omdat `Project: Clone + PartialEq` is en klein blijft.

**Gelijktijdig bewerken:**
- De echo van de eigen opslag wordt herkend (`bezig_opslaan`, app.rs:207-231).
- Wijzigt iemand anders het project terwijl jij niet-opgeslagen wijzigingen hebt, dan verschijnt een `Panel::top("extern")`-balk: "Hun versie overnemen" of "Mijn versie houden" (app.rs:872-886).

**Sneltoetsen** (app.rs:636-730):
- Ctrl+S, Z/Y/Shift+Z, D, A, Esc en Delete.
- Pijltjes verschuiven 1 px, met Shift 10 px. De modifiers komen uit de `Event::Key` zelf, omdat Shift binnen één frame al losgelaten kan zijn.
- `egui_wants_keyboard_input()` voorkomt dat Delete in een tekstveld een element weggooit.
- **Klembord:** `Event::Copy/Cut/Paste` van de browser. Elementen gaan als JSON (`Klembord { vertoon_elementen }`) naar het systeemklembord, zodat plakken ook tussen tabbladen werkt. Zonder een Paste-event valt het na 250 ms terug op het interne klembord.

**Drag-and-drop van media** (app.rs:732-744, net.rs:172-220):
- `raw.dropped_files` wordt gelezen met `bytes_async()` in `spawn_local`.
- Tijdens het slepen staat er een overlay op de voorgrondlaag: zwart 170 alpha met de tekst "Loslaten om te uploaden …" in 26 pt.
- Daarnaast een verborgen `<input type=file>` voor "📂 Bestand kiezen…".
- Er is een uploadteller in het lint, en de media-lijst heeft miniaturen via `egui::Image` met een `max_size` (beheer.rs:436).
- SkirmTAK heeft al iets vergelijkbaars ("⬇ loslaten om te uploaden", skirmtak-ui/src/app.rs:1466). De overlay over het hele scherm is mooier.

**Live variabelen `{{naam|standaard}}`:**
- `vul()` en `variabelen_in()` (`vertoon-model/src/sjabloon.rs`, ongeveer 50 regels, zonder afhankelijkheden).
- In de editor:
  - toont de tekst-eigenschap de gevonden variabelen met hun huidige waarde (paneel.rs:355-366);
  - toont het Live-scherm een tabel naam | live-waarde | Zend | startwaarde (beheer.rs:511-578). De invoer wordt niet overschreven zolang het veld focus heeft. Ctrl+Enter verzendt.
- Een Live-scherm met wanden en de knoppen "▶ Toon nu" en "↩ Terug naar playlist", plus een tabel met verbonden spelers (beheer.rs:580-673).

**Thema en fonts:**
- `set_theme(Dark)` (app.rs:86), met vaste accentkleuren: `ACCENT` (0,150,255), `GIDS` magenta en `WANDLIJN` geel (canvas.rs:10-12).
- `fonts.rs`: fonts laden tijdens runtime (Inter en de uploads). `FontDefinitions` wordt opnieuw opgebouwd met terugvalfonts, en `ab_glyph_ok()` controleert de bytes vóór `set_fonts`, zodat egui niet panikeert.
- Voor SkirmTAK is dit vooral interessant om **Inter** als UI-font te gebruiken. Dat geeft direct een strakkere uitstraling dan de standaardfont van egui, en kost ongeveer 300 KB per gewicht.

### 5.2 Server en protocol: SkirmTAK naar een groot scherm

vertoon neemt tekstopdrachten aan via TCP 5250, UDP 4444, `/ws/data` en `POST /api/var/{naam}` of `/api/vars` (JSON met meerdere waarden). Alles behalve TCP en UDP vraagt Basic auth (docs/ONTWERP.md, "Besturing en live data" en "HTTP-API"). `TOON <wand> <pagina>` zet een pagina vast op een wand, `VRIJ` geeft hem weer vrij.

Er zijn twee manieren om bij de commandopost een scorebord of wallboard op een groot scherm te krijgen:

| | A. SkirmTAK levert zelf `#wallboard` (P2000-patroon, §1.8) | B. SkirmTAK stuurt data naar vertoon |
|---|---|---|
| Inhoud | Live kaart, berichten, SOS, spelers: alles wat SkirmTAK al heeft | Vrij ontworpen pagina's (logo, sponsors, regels, klok, ticker) met `{{blauw_score}}`, `{{rood_online}}`, `{{laatste_omroep}}`, `{{sos}}` |
| Kaart | Ja (walkers) | Nee (alleen beeld of video) |
| Moeite | 1-2 dagen in skirmtak-ui | ½ dag: een Flow (EdgeLinkd) of een kleine task in de server die `POST /api/vars` doet bij wijzigingen. Bij SOS bijvoorbeeld `TOON wand sos-pagina` |
| Scherm | Elke browser op `…/#wallboard` (kijkaccount) | vertoon-speler: browser of Pi (musl, framebuffer) |

**Advies: allebei, in deze volgorde:**
1. Eerst A, want dat is de kern: de commandopost wil een kaart.
2. Daarna B als optionele **"vertoon-uitgang"** in Instellingen of Flows: URL, wachtwoord en welke variabelen.

B kost SkirmTAK bijna niets, zeker omdat er al een flows-engine is. Organisatoren kunnen dan het scorebord bij de ingang of kantine op hun eigen manier vormgeven.

### 5.3 Wat SkirmTAK eraan heeft

1. **Veldkaart-editor** voor spawns, doelen/vlaggen, sectoren, no-go-zones en de safezone. Het is **hetzelfde canvas-patroon** als vertoon, maar op de walkers-kaart:
   - de `Sleep`-enum;
   - hit-tests met de walkers-`Projector` in plaats van `Weergave`;
   - verplaatsen, 8 handgrepen voor rechthoekige zones, en hoekpunten slepen voor polygonen;
   - een lasso, Shift-selectie en pijltjes;
   - een eigenschappenpaneel rechts (naam, soort, team, kleur, straal, punten);
   - een lagenlijst met oogje (Spawns, Doelen, Zones);
   - undo/redo via snapshots.

   Opslaan kan als markers of datapakket naar ATAK (CoT-shapes), dat bestaat al in Bestanden. Snappen naar raster of veldgrens is optioneel.
2. **Eigen dashboard met sleepbare tegels.** De Overzicht-tegels uit §4.7 kunnen in een "bewerken"-modus verplaatst en geschaald worden op een raster met snap. Het canvas uit vertoon werkt op een eigen coördinatenstelsel met raster, dus dat past 1-op-1. De indeling wordt bewaard in eframe-persistence.
   - Hetzelfde mechanisme maakt de **wallboard-indeling instelbaar**: kaart links of rechts, berichten, klok, teamscores.
   - Lichter alternatief: vaste layouts in Overzicht en Wallboard, en egui_tiles (UI-WIDGETS.md) als je alleen splitsen of slepen wilt. Het vertoon-canvas is beter als je een *vrije* indeling wilt.
3. **Undo/redo met `leg_vast()`** voor Instellingen, de wizard en de veldkaart-editor. Het werkt zodra de toestand `Clone + PartialEq` is (bijvoorbeeld `Config`/`Instellingen`). Met de balk "niet opgeslagen" en Ctrl+S erbij voelen de formulieren veel vertrouwder.
4. **Lint met knopgroepen.** Zwakke groeplabels ("Invoegen", "Uitlijnen", "Zoom"), `add_enabled` in plaats van fouten achteraf, en de status rechts uitgelijnd. Voor de werkbalk van de Kaart-tab is dit een goed voorbeeld.
5. **Eigenschappenpaneel als `Grid` met twee kolommen**, met `DragValue` (prefix/suffix), segmentknoppen en `kleurknop`. Bruikbaar voor de marker-details op de kaart, de instellingen van PMR-kanalen en mesh-nodes, en spelerdetails.
6. **"Hun versie of mijn versie"-balk.** Meerdere beheerders bewerken soms tegelijk Instellingen of Team. SkirmTAK krijgt live notices, dus dit patroon past daar direct.
7. **Drag-and-drop-overlay over het hele scherm** in Bestanden en Datapakketten (app.rs:732-744).
8. **Sjabloontekst met `{{…}}`** (`vul()`, 30 regels) voor omroep-sjablonen in de Commandopost ("{{team}} naar {{doel}}, start over {{min}} min"), voor briefings in Team en voor de wallboard-ticker.
9. **Inter als UI-font** en de vaste accentkleuren. Vervang de lichtblauwe accent van vertoon door het amber van SkirmTAK (#f2a541, uit de mockup).

---

## 6. kaartpraat (kaart + Matrix-chat)

**Bron:** `kaartpraat`. Paden zijn relatief aan `crates/kaartpraat-ui/src/`, tenzij anders vermeld.

**Gelezen:**
- README, `docs/FO.md` en `docs/TO.md` (§5 Kaart, §7 Matrix, §8 Realtime);
- `docs/spikes/S2.md`;
- `stijl.rs`, `dock.rs`, `markers.rs`, `gebieden.rs`, `voorjou.rs`, `sessie.rs`, `chat/venster.rs`, `chat/meldingen.rs` en `chat/patroon.rs`;
- delen van `app.rs` (2664 regels);
- `kaartpraat-server/src/tegels.rs`.

**Screenshots van de live app** (zonder account) (lokaal gemaakt, niet in de repo):

| Bestand | Wat |
|---|---|
| `kp-desk.png` | desktop |
| `kp-mob.png` | mobiel, 390 px |
| `kp-tip.png` | kaartje van een drop |
| `kp-rooms.png` | room-browser |
| `kp-weergave.png` | menu Weergave |

**kaartpraat-heelal** (`kaartpraat-heelal`) is dezelfde git-repo (zelfde GitHub-remote) op de branch **`heelal-1a`**, 28 commits voor op main.
- Er is één extra crate, `kaartpraat-heelal`: een **3D-globe in Bevy 0.20 + bevy_egui 0.43** (WebGPU met WebGL2 als terugval, `big_space`, LOD, MVT-tegels: wereld tot z6, NL tot z15).
- Ontwerp: `docs/superpowers/specs/2026-12-11-heelal-globe-design.md`.
- Voor SkirmTAK niet relevant: een globe voegt niets toe op een veld van 20 ha, en Bevy is een heel andere stack.

### 6.0 Versies, crates en licentie

- **egui/eframe 0.38**, op **wgpu** in plaats van glow. Dit is de eerste van de drie apps op 0.38. De UI heeft een eigen workspace, omdat walkers 0.68 en SurrealDB botsen op `i_overlay` (Cargo.toml:4).
- **Crates in de UI** (`crates/kaartpraat-ui/Cargo.toml`):
  - `walkers 0.68` met **`mvt`** (vectortegels);
  - **`egui_dock 0.23`** (docking, dus niet egui_tiles);
  - `egui-phosphor 0.15` (iconen);
  - `egui_commonmark 0.27`;
  - `egui_json_tree 0.19`;
  - `egui_plot 0.39`;
  - `egui_extras 0.38` (datepicker, image);
  - `ewebsock 0.8`, `ehttp 0.6`, `geo 0.33`, `jiff`, `chrono`.

  Alle UI-crates zijn bijgewerkt voor egui 0.38. Ook de Phosphor-variant die UI-WIDGETS.md op 0.37 miste, is er.
- **Server:** axum, **SurrealDB 4 ingebed** (surrealkv, `change_log` met `seq`), `pmtiles 0.26` (MmapBackend), **Tuwunel** als Matrix-server met een eigen appservice (`kaartpraat-matrix`).
- **Chat:** een eigen, dunne Matrix-client: ruma-typen met `ehttp`, long-poll `/sync`, `/messages` en `/send` met local echo (`chat/client.rs`). Er is geen matrix-sdk, zodat de wasm klein blijft (TO §1a).
- **Licentie: `license = "UNLICENSED"`** (Cargo.toml:10, ook op heelal) en geen LICENSE-bestand. Dit is anders dan bij P2000 en vertoon (MIT).
  - Juridisch is code overnemen in een MIT/Apache-project dus pas netjes als de auteur dat expliciet toestaat. Dat is dezelfde persoon, dus het is één beslissing.
  - **Advies:** zet kaartpraat op MIT (of MIT OR Apache-2.0) voordat er code naar SkirmTAK gaat, of neem alleen *ideeën* over en schrijf de code opnieuw. De helpers zijn klein genoeg om dat in minuten te doen.
  - De fonts zijn Inter (OFL) en Phosphor (MIT).

### 6.1 UI-patronen (wat het mooi maakt)

**Zachte stijl in één module** (`stijl.rs`):
- `Palet { bg, paneel, rand, tekst, zwak, bubbel, hover, schaduw }` als `LICHT` en `DONKER` (stijl.rs:9-41), overgenomen uit de CSS van de Leptos-versie.
- `zachte_stijl(ctx)` gebruikt `ctx.all_styles_mut` (beide thema's tegelijk):
  - `item_spacing (10,8)`, `button_padding (12,6)`, `window_margin 14`;
  - corner radius 10 en vensters 14;
  - zachte schaduwen (blur 18 en 14);
  - `inactive.bg_stroke = NONE` (knoppen zonder rand, wel met een vlak);
  - selectie in de accentkleur;
  - tekstgroottes 15 / 12,5 / kop 18 in SemiBold (stijl.rs:93-150).
- `fonts()`: **Inter Regular + SemiBold** (een eigen family "vet"), daarna de standaardfonts van egui, en **Phosphor** als terugval, ook in "vet" (stijl.rs:73-92).
- `naamkleur(naam)`: een vaste kleur per mxid, zoals Element. `avatar()`: een rond rondje met de eerste letter.
- `nl_datum()`: "za 5 dec 14:52".
- **Dit is het meest directe antwoord op "SkirmTAK moet er mooier uitzien":** precies deze 200 regels, met het palet uit de mockup en amber als ACCENT in plaats van groen.

**Thema:**
- Bij de eerste start volgt het thema het systeem (`ctx.system_theme()`); de keuze gaat daarna naar localStorage (app.rs:346-352).
- De **kaartstijl wisselt mee**: `Style::protomaps_dark()` of `protomaps_light()` (app.rs:332-334, 463).

**Menubalk in plaats van een knoppenrij** (FO F19, app.rs:1160-1172):
- `egui::MenuBar` met menu's: Weergave, Profiel, Voorkeuren, Groepjes. Elk heeft een Phosphor-icoon, plus twee toggles in accentkleur ("✨ Voor jou", "# Rooms") en een zwakke hint.
- Het menu **Weergave** (`kp-weergave.png`) bevat checkitems met icoon:
  - panelen: Voor jou en chats, Rooms, Filters, Replay;
  - kaartlagen: Gebieden kleuren, Gebiedsgrenzen, Heatmap, Widgets (proef);
  - een link "Lichte versie".
- **Voor SkirmTAK een sterk alternatief voor 15 tabs:** een menubalk met Weergave (panelen, lagen) en Beheer (Verbindingen, Certificaten, Instellingen, API).

**Docking met `egui_dock`** (`dock.rs`, app.rs:2017-2026):
- `enum Tab { Kaart, Widgets, Room(id), Groepje(id) }`.
- De kaart is een vast tabblad.
- De eerste chat opent **rechts naast de kaart** (`split(Right, KAART_DEEL = 0.6)`); volgende chats komen als tabblad in hetzelfde vlak (`open_naast`).
- `sync(open_rooms)` houdt de tabs gelijk met het chatmodel, en de kaart komt altijd terug.
- Tabs kun je slepen, splitsen en **losmaken als venster**.
- `egui_dock::Style::from_egui(ui.style())` neemt de zachte stijl over.
- De hele module is 218 regels inclusief tests.

**Chat zoals Element** (`chat/venster.rs`):
- **Bubbels:** eigen berichten rechts in de accentkleur met witte tekst; andere links met avatar.
  - Kop (avatar en naam) alleen bij een nieuwe afzender of na 5 min pauze (`kop_tonen`, venster.rs:35-41).
  - Hoekradius 16 met één scherpe hoek bij het eerste bericht van een reeks.
- **Invoerbalk:** rond (corner radius 18), zonder rand op het tekstveld, met een ronde verzendknop met `PAPER_PLANE_RIGHT` (venster.rs:95-110).
- **Tijdlijn:** `stick_to_bottom`, een knop "oudere berichten" (pagineren) en een lege toestand "Nog geen berichten. Zeg hallo!".
- **Ongelezen in de tabtitel:** "Sneek (3)" (`tab_titel`).
- **mIRC-flits:** een venster pulseert 3 s bij een nieuw bericht (`puls`, venster.rs:44-52).
- **Browsermeldingen** (`chat/meldingen.rs`): alleen bij een DM of als je naam genoemd wordt, als de tab verborgen is en je toestemming gaf. De tekst noemt **wie en waar, nooit het bericht** (lockscreen-privacy). De toestand `NietOndersteund` is nodig voor iOS.
- **Rechtsklik** op een naam of bericht: Privébericht of Melden.
- **Thema per room** (`chat/patroon.rs`): een procedureel patroon achter de tijdlijn (alpha 20) en een accentkleur per room.

**Kaartje bij een marker** (`kp-tip.png`, `tooltip` app.rs:1426-1560):
- Een venster met een groot icoon in de categoriekleur, de titel, en een zwakke regel "oproep · overig · demo".
- Regels met icoon: 🕑 tijd, 📍 plaats, 👥 "0 komen · 5 geïnteresseerd".
- Knoppen ♡ **Ik kom ook** / ☆ Interesse, 💬 **Chat** en ⚑ melden.

**Zijpaneel "Voor jou"** (`kp-desk.png`):
- Een lijst met een rond of vierkant icoon in de categoriekleur, de titel afgekapt met "…", en daaronder zwak "nog 4 dagen · Joure".
- Daaronder "Chats", met een lege toestand.
- Een knop "📍 Kies je plaats" als die nog niet gekozen is.

**Room-browser** (`roombrowser.rs`, `kp-rooms.png`):
- Een venster met een zoekveld, een sorteer-ComboBox (naam, leden, online, activiteit) en ↻.
- Een uitklapbare boom: Groepjes, Lobby, Gebieden, Interesses, Evenementen.
- Per room een avatar met naam en een zwakke regel "2 leden".

**Zoomknoppen** rechtsonder als één afgeronde kolom met + en − (beide screenshots). Ze zijn groot genoeg voor een vinger.

**Mobiel** (`kp-mob.png`) is het **zwakke punt**:
- De menubalk wordt afgekapt na "Weergave".
- Het zijpaneel verdwijnt, en de dock-tab "Kaart" neemt ruimte in.
- Een `smal()`-modus zoals in P2000 ontbreekt.
- Voor SkirmTAK (spelers op telefoons) moet je dit dus **niet** overnemen. Neem de P2000-aanpak.

**Een widgetgalerij als ontwerpproef** (`galerij.rs`, 982 regels; Weergave › Widgets): alle bouwstenen op één tab. Een **Leptos-versie** op `/leptos/` diende ter vergelijking; de keuze bleef egui (FO §6.7). Voor SkirmTAK is zo'n galerij-tab (alleen in debug of voor beheer) een goedkope manier om de stijl te beoordelen.

### 6.2 Kaartfuncties

**Eigen vectortegels** (TO §5, S2, `kaartpraat-server/src/tegels.rs`, app.rs:32-48):
- `pmtiles extract` met de Protomaps-planeet, bbox NL en z0-15: 2,0 GB in ongeveer 75 s, maandelijks ververst via een systemd-timer.
- De server levert `/tegels/{z}/{x}/{y}.mvt` **ongewijzigd gzip** uit (`Content-Encoding: gzip`, `max-age` een week; p95 0,7 ms). 204 betekent een lege tegel.
- De client gebruikt `EigenTegels: TileUrls` (512 px, max z15) met `HttpTiles::with_options_and_style(.., Style::protomaps_light|dark())`.
- **Vereist:** walkers 0.68 met `mvt` en **eframe op wgpu** (WebGPU of WebGL2; wasm 3,1 MB gzip; 8-17 ms per frame op een telefoon).
- De walkers-feature `pmtiles` leest alleen lokale bestanden. In de browser is het server-endpoint dus nodig.

**Clustering op het scherm** (`markers.rs:13-26`):
- `clusters(punten, cel)`: een gulzige groepering in schermpixels, waarbij het middelpunt het gemiddelde van de leden is. Het zijn 15 regels en ze zijn getest.
- Een cluster tekent een donkere bol met witte rand en het aantal. De tooltip noemt de eerste 4 leden plus "… en N meer".
- Klik op een cluster geeft alle ids (`geklikt: Vec<id>`).
- Een **badge op de cluster** als er een bijzonder lid in zit (het handje "zoekt gezelschap", markers.rs:96-100).
- Losse markers krijgen per soort een andere vorm: cirkel (evenement), afgerond vierkant (drop), accentring (community).

**Kleur naar tijd:** `nabijheid(begin, eind, nu)` geeft 1,0 als iets bezig is, −0,1 per dag in de toekomst (minimaal 0,35) en 0,45 als het voorbij is. Daarna maakt `donkerder()` de kleur donkerder (markers.rs:166-188).

**Gebiedsvlakken met "N online"** (`gebieden.rs`): `niveau_voor_zoom` (z<8 provincie, 8-10 gemeente, ≥11 woonplaats), trianguleren, `gebied_op()` voor een klik op een vlak, en kleuren en grenzen apart aan of uit.

**Privacy van aantallen** (TO §8, `kaartpraat-proto/src/room.rs:150-160`):
- `enum Aantal { Weinig, Precies(n) }`: 0 wordt weggelaten, 1-4 wordt **"<5"**, de rest **naar beneden afgerond op een veelvoud van 5**. Zo verraadt één extra persoon niets.
- Het anti-doel uit het FO (§2): "nooit personen op de kaart". Er wordt alleen geteld per gebied, en een persoon telt mee in een *zelfgekozen* thuisplaats, nooit op de echte locatie.

**Heatmap van aantallen** (`gebieden.rs:166-250`):
- Per gebied een zachte vlek als **mesh-waaier** (3 ringen, 28 stappen, alpha loopt naar 0). Er is geen textuur nodig, anders dan bij P2000.
- De kleur volgt een log-schaal ten opzichte van het drukste zichtbare gebied.
- Bron: online-aantallen of chatactiviteit.

**Replay** (`replayvenster`, app.rs:1880-1930; `replay.rs`):
- Een venster met een tijdschuif over een periode, afspelen of pauzeren, en een lijst waarin markeert wat er op dat moment loopt (zoals P2000).
- De markers kleuren dan naar de replay-tijd (`MarkersLaag.nu`).
- Er zijn ook kwartier-snapshots van de online-aantallen (90 dagen bewaard).

**Filters** (`filters.rs`):
- Tijdkeuze: nu, vandaag, dit weekend (goed uitgezocht vanaf woensdag of zondag) en een datumbereik.
- Straal in km rond een punt of je eigen positie (niet opgeslagen), minimale opkomst, soort, categorie en tekst.
- Dezelfde filters gelden voor kaart, lijst, replay en room-browser. Ze zijn unit-getest.

**"Voor jou"** (`voorjou.rs`):
- `score(e, omgeving, nu)` rangschikt op nabijheid: eigen plaats > gemeente > favorieten > buren > rest.
- Daarnaast tellen mee: binnenkort, interesse-match en community.
- Wat voorbij is, valt af.
- Het is **een volgorde, geen filter**: de rest blijft zichtbaar.
- Een drop zegt hoe lang hij nog staat ("nog 4 dagen"). Er zijn 8 tests.

**Plaatsen:** rechtsklik of lang drukken op de kaart geeft "Evenement / drop hier plaatsen" (`KlikLaag`, markers.rs:141-165).

### 6.3 Accounts, chat en Matrix (functies)

- **Bezoeker → gast → lid** (FO F8, TO §7):
  - een bezoeker kijkt zonder account;
  - wie iets doet (chatten, "ik kom ook"), kiest **eenmalig een naam**. De appservice registreert `@naam` zonder wachtwoord; het token staat in localStorage (`sessie.rs`);
  - een gast wordt lid door een wachtwoord toe te voegen, de voorwaarden te accepteren en een leeftijd op te geven. Id, geschiedenis en aanmeldingen blijven;
  - gasten die 30 dagen niets deden en nooit een bericht stuurden, worden opgeruimd;
  - een beheerder-loginlink `#token=…` (`token_uit_hash`).
- **Matrix via Tuwunel en een appservice:**
  - federatie, versleuteling en zelf rooms aanmaken staan uit;
  - de bot maakt rooms lui aan (bij het eerste openen) en zet mensen erin bij een aanmelding;
  - alle events gaan naar de appservice: moderatielog, tellingen en "online";
  - in Element kun je meepraten in bestaande rooms, maar niets nieuws beginnen (TO §7).
- **Evenementen:** "Ik kom ook" of "Interesse" zet je automatisch in de room van het evenement. Na afloop wordt de room na 30 dagen alleen-lezen.
- **Groepjes en uitjes** (F11, gebouwd): een datumprikker met 1-8 opties (ja/misschien/nee), plannen of afgelasten, ik ga/misschien, bot-meldingen in de chat, tips met stemmen, een iCal-feed, en "namen of alleen aantallen" per groepje. Privé betekent onvindbaar: "niet gevonden", nooit "geen toegang".
- **Moderatie:**
  - een meldknop bij elk bericht, elke gebruiker en elk evenement;
  - een moderatorscherm (`moderatie.rs`);
  - logs 6 maanden bewaard;
  - een disclaimer bij de eerste keer chatten;
  - foto's worden hercodeerd zonder EXIF.

### 6.4 Wat SkirmTAK eraan heeft

**Functies:**

1. **Offline kaart op het veld.** SkirmTAK heeft het meeste al:
   - `veldkit.rs` haalt per veld **PDOK-luchtfoto 8 cm als MBTiles** op (`mbtiles_pad`, veldkit.rs:107) voor het ATAK-datapakket;
   - het veldobjecten-GeoJSON bestaat ook al.

   De goedkoopste stap is daarom een **server-endpoint `/tegels/veld/{slug}/{z}/{x}/{y}` uit die MBTiles**, als rastertegels (SQLite, `rusqlite` is al in gebruik). Dat is het patroon van kaartpraat, maar dan raster.
   - **Voordelen:** werkt met de huidige walkers 0.64 en glow, geen upgrade nodig, en de webapp op het veld werkt zonder internet met dezelfde luchtfoto als ATAK.
   - **Daarna optioneel:** een **vectorkaart** (straten, paden, gebouwen) met `pmtiles extract --bbox=<veld+marge> --maxzoom=16`. Dat is een paar MB per veld, of ongeveer 2 GB voor heel NL als de server dat wil. Dit vraagt de **upgrade naar egui 0.38 en eframe op wgpu** (+walkers 0.68 mvt). Ook ATAK kan pmtiles niet direct lezen, dus het blijft voor de webapp.
   - **Moeite:** raster uit MBTiles ½-1 d; vector 2-3 d inclusief de upgrade.
2. **Clustering** (`markers.rs:13-26`) voor spelers, markers en mesh-nodes op lage zoom, en vooral voor de **publieke live-kaart** en de **velden-kaart** (de 60+ gele stippen in `shots/sk/sk-kaart.png`). Badge op een cluster als er een SOS of medic in zit. **½ d.**
3. **Heatmap na de skirm** in Terugkijken (`app/terug.rs`): waar is gelopen of gevochten. Twee varianten:
   - gaussian-textuur zoals P2000 (§1.6) uit alle posities;
   - vlakken per sector of team zoals kaartpraat (`HeatLaag`, een mesh-waaier).

   Per team in teamkleur, of uitgesplitst naar fase en tijd met de replay-schuif. **1 d.**
4. **Chat in tabbladen met docking voor de Commandopost** (zoals ATAK GeoChat):
   - `egui_dock` met de Kaart als vast tabblad, en tabs voor **Alle**, **per team/groep** en **privé per callsign**;
   - ongelezen in de tabtitel, de mIRC-flits, Element-bubbels in de **teamkleur** (in plaats van een accent per room), en kop alleen bij een nieuwe afzender;
   - de chats lopen al via CoT (`/api/chat`, `Target::Group` en `Callsign`, app.rs:1525-1552), dus het is vooral UI.
   - **Moeite:** 2-3 d. Op egui 0.37 egui_dock 0.22, op 0.38 de 0.23 zoals kaartpraat.
   - **Alternatief zonder crate:** tabs boven de chatkolom met `selectable_value` (½ d). Docking loont pas als je echt kaart, chat en spelers naast elkaar wilt (commandopost-laptop). Vergelijk met de Vensters-modus van P2000 (§1.9).
5. **Matrix-koppeling** (los en optioneel). Een **bridge GeoChat ↔ Matrix-room per team en per evenement**, via een appservice (zoals `kaartpraat-matrix`) of een simpele bot.
   - Organisatoren en spelers praten dan vóór en na de skirm verder in Element. Het datumprikker- en agendadeel van Team krijgt een "kanaal".
   - De server (Tuwunel) staat er al voor kaartpraat. Een eigen namespace `@skirm-…` of een aparte appservice is nodig.
   - **Moeite:** 3-5 d (bridge, rechten, accounts). Doe dit pas als er vraag naar is.
6. **Gastaccounts voor spelers** die snel meedoen. Het patroon "eenmalig een naam kiezen → gast-token in localStorage → later een wachtwoord toevoegen":
   - Bij SkirmTAK betekent dit: een QR of link per speldag, dan "kies je callsign", en de server maakt een tijdelijke user met certificaat of profiel (de bestaande enrollment-route). Opruimen na N dagen zonder activiteit.
   - Combineer dit met het bestaande koppelen via QR (`koppel_venster`, app.rs:2352).
   - **Moeite:** 1-2 d (vooral server en rechten).
7. **Privacy voor een publieke live-kaart:** het `Aantal`-patroon ("<5", afronden op 5) en "geen personen op de kaart".
   - Een publieke kijk-URL toont alleen **teamtellers per sector of veld** ("Blauw 10-15 in sector C"), een heatmap met vertraging, of posities met **≥ N min vertraging**, en nooit callsigns.
   - Geschikt als "live stand" voor toeschouwers of ouders.
   - **Moeite:** 1 d, bovenop de wallboard.
8. **Evenementen met "Ik kom ook".** SkirmTAK Team heeft al een agenda, datumprikker en score (`team.rs:399`). Neem van kaartpraat over:
   - het **kaartje-ontwerp** (icoon in categoriekleur, tijd, plaats, "12 komen · 3 misschien", knoppen);
   - **kleur naar tijd** op de velden-kaart (speldagen dichtbij fel, ver weg donker);
   - de **iCal-feed** per speler;
   - de regel "namen of alleen aantallen".
   - **Moeite:** 1 d.
9. **"Voor jou"-volgorde** voor de velden- en speldag-lijst: eigen veld > velden in je regio > favorieten > rest, plus binnenkort. Het is een volgorde, geen filter. **½ d** (`score()` is 20 regels).
10. **Browsermeldingen** (Notification API) voor de commandopost bij SOS, een privébericht of als je callsign genoemd wordt, alleen als de tab verborgen is. De tekst noemt alleen wie en waar. **½ d.**

**UI:**

11. **`stijl.rs` als blauwdruk voor de stijlmodule van SkirmTAK** (§7 U1): het palet per thema, `all_styles_mut`, zachte radius en schaduw, Inter met SemiBold, Phosphor als terugval, `avatar` en `naamkleur`.
12. **Menubalk** (Weergave / Beheer / Account) in plaats van 15 tabs, *of* de linkernavigatie uit UI-WIDGETS.md. Combineren kan ook: een smalle linkernavigatie voor de werkschermen en een menu Weergave voor panelen en lagen.
13. **Een widgetgalerij-tab** (beheer, verborgen) om de stijl te beoordelen.
14. **Grote zoomknoppen** rechtsonder op de kaart en **rechtsklik of lang drukken** voor "marker / spawn hier" (SkirmTAK heeft al rechtsklik; lang drukken toevoegen voor telefoons).

---

## 7. Gecombineerd eindvoorstel (vervangt §4 als werklijst)

**Uitgangspunten:**
- Donker thema uit `docs/img/roadmap/ui-refresh.svg`, met amber accent (#f2a541). Licht thema als optie, met `system_theme()` als standaard.
- Alle tekst via `t()`.
- Moeite in werkdagen (d) voor één ontwikkelaar die de code kent. Het zijn grove schattingen.

**Bronnen in de tabellen:**
- **P** = P2000 (MIT);
- **V** = vertoon (MIT, alleen in `Cargo.toml`);
- **K** = kaartpraat (UNLICENSED, eerst een licentie kiezen of de code opnieuw schrijven);
- **W** = UI-WIDGETS.md.

### 7.0 Eerst beslissen: egui 0.37 of 0.38

| | Blijven op 0.37 + glow | Naar **0.38 + wgpu** (zoals kaartpraat) |
|---|---|---|
| Krijg je erbij | — | Vectortegels (walkers 0.68 mvt), egui_dock 0.23, egui-phosphor 0.15, mooiere tabellen en `EmbeddedView` voor Flows (W §0) |
| Kost | — | ½-1 d upgrade + ½ d wgpu-test (WebGL2-terugval). Toasts: egui-notify heeft nog geen 0.38, dus eigen toast-Area (60 regels, P 2708-2722) |
| Advies | — | **Upgraden aan het begin van de UI-refresh.** Kaartpraat bewijst dat de hele stack (dock, phosphor, walkers mvt) op 0.38 werkt, ook op telefoons |

### 7.1 UI-patronen (opschonen; geen nieuwe functionaliteit)

| # | Wat | Bron | Waar in SkirmTAK | Moeite |
|---|---|---|---|---|
| U1 | **Stijlmodule:** palet per thema, `all_styles_mut`, radius en schaduw, spacing, Inter met SemiBold, Phosphor, `badge`, `stip`, `kaartje(rand)`, `sectie`, `avatar`, `naamkleur`, `leesbaar_op` | K stijl.rs; P 441-456, 1068-1081; V fonts | nieuw `ui_stijl.rs`, vanuit `App::new` (app.rs:334) | 1 d |
| U2 | **Navigatie:** linkernavigatie (W §5.3) of menubalk (K F19) in plaats van 15 tabs; een smalle bovenbalk met live-stip, veld, "N online", SOS-badge en status rechts | W; K app.rs:1160; P 1263-1349; V 748-789 | `statusbalk` (app.rs:429), tabbalk | 1 d |
| U3 | **Commandopost-berichten** als Element-bubbels of kaartjes met **teamkleur-rand**, kop alleen bij een nieuwe afzender, vers-fade, SOS in rood | K venster.rs; P 1676-1767 | `commandopost_tab` (app.rs:1507) | 1 d |
| U4 | **Kaart:** één zwevend lagenpaneel (of het menu Weergave), detailvenster of kaartje rechtsboven, labels met donkere achtergrond, grote zoomknoppen, lang drukken op telefoons | P 1946-2036; K tooltip 1426 | `kaart_tab` (app.rs:877) | 1 d |
| U5 | **Tabellen** Spelers en Verbindingen: stip, badges, kolommenmenu, sorteren, vaste kopregel | P tabel.rs; W §5.5 | app.rs:1066, 1167 | 1 d |
| U6 | **Filterkolom** (checkboxes in teamkleur, collapsibles, presets, debounce); op smal scherm een venster | P 1351-1513 | Commandopost, Terugkijken | 1 d |
| U7 | **Formulieren:** Grid met twee kolommen, `DragValue` met suffix, segmentknoppen, `add_enabled`, balk "niet opgeslagen" met Ctrl+S, en **undo/redo via `leg_vast`** | V paneel.rs, app.rs:245-287 | Instellingen (app.rs:1857), wizard, Team | 1-1½ d |
| U8 | **Toasts, Modal en notificatiebel** (zwevende knop met teller en paneel) | W §5.1-2; P 2708; V | overal | 1 d |
| U9 | **Mobiel:** `smal()` onder 600 px; alleen kaartjes en de kaart, filters in een venster, een bovenbalk die doorloopt. *Niet* de kaartpraat-aanpak, die op 390 px afkapt | P 912-915, 2844-2870 | spelersweergave | 1 d |
| U10 | **Drag-and-drop-overlay** over het hele scherm, lege toestanden met één grote knop, en een widgetgalerij-tab (beheer) | V 732-744; K galerij.rs | Bestanden, overal | ½ d |

Subtotaal **ongeveer 9-10 d**. De volgorde U1 → U2 → U3 → U8 geeft de meeste zichtbare winst in de eerste 4 dagen.

### 7.2 Nieuwe functies

| # | Wat | Bron | Waar in SkirmTAK | Moeite |
|---|---|---|---|---|
| F1 | **Wallboard `#wallboard`** voor de commandopost: klok, speltijd, online, SOS, kaart op 42 %, grote berichten, ticker; kijkaccount | P 2314-2588 | nieuw scherm | 1-2 d |
| F2 | **Offline kaart in de webapp uit de bestaande veld-MBTiles** (`/tegels/veld/{slug}/…`, raster); daarna optioneel **pmtiles-vector** per veld | K tegels.rs, TO §5; SkirmTAK veldkit.rs:107 | server + `kaart.rs` | ½-1 d (raster) · +2 d (vector, na 7.0) |
| F3 | **Clustering** van markers, velden en spelers op lage zoom, met een SOS- of medic-badge op het cluster | K markers.rs:13-100 | `kaart.rs`, velden-laag | ½ d |
| F4 | **Chat in tabbladen of docking** in de Commandopost: Alle / team / groep / privé per callsign, ongelezen-teller, flits, browsermelding (wie en waar, niet de tekst) | K dock.rs, venster.rs, meldingen.rs | Commandopost | 2-3 d (½ d zonder docking) |
| F5 | **Terugkijken:** replaybalk met tijdslider, snelheid en ticker; **heatmap van spelersbewegingen** per team | P replay.rs, 1173-1228; K gebieden.rs:166-250 | `app/terug.rs` | 1½-2 d |
| F6 | **Veldkaart-editor** (spawns, doelen, zones): slepen, handgrepen, lasso, snappen, eigenschappenpaneel, lagen met oogje, undo/redo; opslaan naar de veldobjecten (veldkit, KML naar ATAK) | V canvas.rs, paneel.rs, app.rs | Kaart › ✏ Bewerken | 3-4 d |
| F7 | **Overzicht-dashboard** met tegels en staafjes per team; later tegels verslepen (V-canvas) | P 2039-2075; V | nieuwe tab | 1 d (+1 d bij slepen) |
| F8 | **Gastaccounts** voor speldagen: link of QR, "kies je callsign", tijdelijke user met profiel of certificaat, later "lid worden", automatisch opruimen | K F8, sessie.rs | server + login/koppelen | 1-2 d |
| F9 | **Publieke live-kaart met privacy:** tellers per sector of team (<5, afronden op 5), heatmap of posities met vertraging, geen callsigns | K TO §8, `Aantal` | publieke kijk-URL bovenop F1 | 1 d |
| F10 | **Speldagen als evenement-kaartje:** kleur naar tijd, "N komen · M misschien", namen of alleen aantallen, iCal-feed, "Voor jou"-volgorde | K markers.rs:166-188, voorjou.rs, F11 | Team, velden-kaart | 1½ d |
| F11 | **Vertoon-uitgang:** score, online, SOS en laatste omroep als `{{variabelen}}`; bij SOS `TOON` | V ONTWERP.md | Flow of server-task | ½ d |
| F12 | **Omroep-sjablonen met `{{…}}`** | V sjabloon.rs | Commandopost | ½ d |
| F13 | **Matrix-bridge** GeoChat ↔ room per team of evenement, verder praten in Element | K TO §7, kaartpraat-matrix | server (appservice of bot) | 3-5 d, pas bij vraag |

Subtotaal **ongeveer 18-25 d**, afhankelijk van docking, vector en Matrix.

### 7.3 Volgorde

1. **Sprint 1, basis en zicht (ongeveer 5 d):** 7.0 (upgrade naar 0.38), U1, U2, U3, U8.
2. **Sprint 2, werkschermen (ongeveer 5 d):** U4, U5, U6, U9, F3, F2 (raster).
3. **Sprint 3, commandopost (ongeveer 5 d):** F1, F4, F12, F11, U7.
4. **Sprint 4, na de skirm en het publiek (ongeveer 5 d):** F5, F9, F10, F8, F7.
5. **Los project:** F6 (veldkaart-editor). Daarna eventueel F2 (vector) en F13 (Matrix).

**Licenties (samenvatting):**
- P2000 is MIT en vertoon is MIT (alleen in `Cargo.toml`). Overnemen mag, met een bronregel.
- **kaartpraat is UNLICENSED.** Kies eerst een licentie (MIT OR Apache-2.0, zelfde auteur) of schrijf de helpers opnieuw. Inter is OFL (`OFL.txt` mee), Phosphor is MIT.

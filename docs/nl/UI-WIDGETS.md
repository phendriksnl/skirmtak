# egui-widgets en community-crates voor de SkirmTAK-webapp

*Onderzoek 22-12-2026. Versies en dependencies komen uit de crates.io-API, opgehaald op 22-12-2026.*

## 0. Belangrijk vooraf: egui 0.38 is uit

- **egui/eframe 0.38.0** kwam uit op 01-12-2026 en 0.38.1 op 15-12-2026. SkirmTAK zit nu op 0.37.
- Bijna alle crates hebben al een release voor 0.38. Een paar hebben er nog **alleen** een voor 0.37 (egui-notify, egui-toast, egui-snarl, egui-theme-switch). Eén crate heeft **alleen** een release voor 0.36 of 0.38 en niets voor 0.37 (egui-phosphor).
- Wat 0.38 voor SkirmTAK oplevert:
  - **`egui::EmbeddedView`** plus de crate **`egui_webview`**: een `<iframe>` "in" het egui-canvas op wasm. Dat is precies wat de Flows-tab nodig heeft (zie §4).
  - Tabellen en Grids krijgen een `TableStyle`, worden standaard gestreept en krijgen lijnen, een omlijning en ronde hoeken in `egui_extras::Table`. Daardoor zien alle bestaande `Grid::new(..).striped(true)` er direct netter uit.
  - `CollapsingHeader` met atoms en mooiere inline code.
- **Advies:** kies per crate de versie voor 0.37 (staat in de tabel). Plan daarnaast een kleine upgrade naar 0.38 zodra egui-notify en egui-snarl volgen, of eerder als Flows in een iframe moet.

## 1. Huidige UI (kort)

Ik heb gekeken in `crates/skirmtak-ui/src/app.rs` (2591 regels), `app/team.rs`, `app/terug.rs`, `app/video.rs`, `kaart.rs`, `wizard.rs` en `velden.rs`.

- **Tabs:** `enum Tab` met emoji-namen (`"🗺 Kaart"`, `"📅 Team"`, …, app.rs:21-72). Ze staan als `selectable_value` in een horizontale bovenbalk. Bij 14 tabs loopt die balk vol: er zit al een workaround in die de statusbalk naar een eigen regel verplaatst als hij niet past (app.rs:~2536). Gebruikers zonder beheerrechten zien er 5 (`Tab::USER`).
- **Tabellen:** `egui::Grid::new(..).striped(true)` in een `ScrollArea`. Voorbeelden: clients met 7 kolommen (app.rs:1088), euds (1142) en users (1178). Er is geen sortering, geen vaste kopregel en geen kolombreedtes.
- **Formulieren:** losse `TextEdit`s en labels, af en toe in `Frame::group`.
- **Meldingen:** één `melding: Option<(String, bool, f64)>`, getoond als `Panel::bottom("melding")` met groene of rode tekst (app.rs:2548). Een nieuwe melding overschrijft de vorige en de layout verspringt.
- **Dialogen:** zes `egui::Window`s (nieuwe marker, inloggegevens, koppelen, bulk, hernoemen, `vraag_venster` als bevestiging). Ze zijn niet modaal: je kunt erachter doorklikken.
- **Iconen:** emoji via `monochrome_emoji_fonts`.
- **Kaart:** `walkers` 0.64. Voor egui 0.37 bestaat al 0.67, voor 0.38 is er 0.68.

## 2. Wat egui zelf al biedt (geen extra crate nodig)

| Ingebouwd | Sinds | Gebruik in SkirmTAK |
|---|---|---|
| `egui::Modal` | 0.31 | Vervangt `vraag_venster`, de dialogen voor verwijderen/blokkeren en `hernoem_venster`: echte modaal met dimmed achtergrond en Esc om te sluiten. |
| `egui::Panel::left(...)` | (Panel-API 0.37) | Linkernavigatie in plaats van 14 tabs bovenaan. |
| `RangeSlider` | 0.37 | Tijdvenster in de "terug"-weergave (terug.rs), bereik van PMR-kanalen. Daarmee is `egui_double_slider` overbodig. |
| `CompletionPopup` | 0.37 | Autocomplete voor callsign/speler in Commandopost en Team. Daarmee is `egui_autocomplete` overbodig. |
| `Sides`, `Aligned`, `ui.columns` | 0.37 | Kaartjes en dashboardregels links/rechts uitlijnen. |
| `global_theme_preference_buttons` | 0.37 | Licht/donker/systeem-knop in Account of Instellingen. |
| `StyleProvider` (feature `experimental`) | 0.37 | Knopklassen zoals "primary" (groen) en "danger" (rood). Experimenteel, dus nog even wachten. |
| `egui_extras::TableBuilder` | — | Tabellen met vaste kopregel, kolombreedtes, resizen en virtualisatie (`body.rows`). Sorteren doe je zelf met klikbare kopcellen. |
| `egui_extras::DatePickerButton` (feature `datepicker`) | — | Speeldag kiezen in Team en geldigheid van certificaten. |
| `egui_extras` image loaders (`all_loaders`/`image`, `svg`) | — | SVG/PNG-logo's en een eigen iconenset in plaats van emoji. |
| `egui_extras::StripBuilder` | — | Vaste en flexibele vlakken, bijvoorbeeld Kaart naast Commandopost-chat. |
| `egui_kittest` | — | UI-tests en snapshot-screenshots voor de wizard en het inloggen (dev-dependency, MIT/Apache). |

egui_extras **0.37.0** hoort bij egui 0.37 en heeft licentie MIT OR Apache-2.0.

## 3. Community-crates

Legenda: ✅ heeft een release voor egui 0.37 · ⚠ geen release voor 0.37 · wasm = werkt met wasm32-unknown-unknown (puur Rust, geen threads en geen bestandssysteem nodig, tenzij anders vermeld).

### Layout en navigatie
| Crate | Versie voor 0.37 (nieuwste) | Licentie | 0.37 | Wat, en waar in SkirmTAK |
|---|---|---|---|---|
| **egui_tiles** (rerun) | 0.18.0 (0.19 → 0.38) | MIT/Apache | ✅ | Tegels/tabs die je kunt splitsen en slepen. Bijvoorbeeld een "Commandopost"-weergave met Kaart, Chat en Spelers naast elkaar. Actief onderhouden door Rerun. |
| **egui_dock** | 0.22.0 (0.23 → 0.38) | MIT | ✅ | Docking zoals in een IDE, met tabs die je kunt losmaken. Zwaarder dan tiles; voor een webbeheerapp waarschijnlijk te veel. Wel goed onderhouden. |
| egui_flex (hello_egui) | 0.9.0 (0.10 → 0.38) | MIT | ✅ | Flexbox-achtige rijen die meegroeien en omslaan. Handig voor responsieve formulieren en kaartjes op een telefoon. |
| egui_taffy | 0.15/0.16 (0.17 → 0.38) | MIT | ✅ | CSS flex/grid via taffy. Krachtig, maar je moet een nieuwe manier van layouten leren. |
| egui_router (hello_egui) | 0.10.0 | MIT | ✅ | Routes met paginatransities en URL-hash (`#/spelers`), zodat de terugknop van de browser werkt. Leuk, maar optioneel. |

### Meldingen
| Crate | Versie voor 0.37 | Licentie | 0.37 | Opmerking |
|---|---|---|---|---|
| **egui-notify** | 0.24.0 (laatste, 30-10-2026) | MIT | ✅ (nog geen 0.38) | Toasts rechtsonder of rechtsboven, gestapeld, met niveaus success/info/warning/error, voortgangsbalk en sluitknop. Eenvoudige API: `toasts.success("…").duration(..)`. **Vervangt `self.melding`.** |
| egui-toast | 0.23.0 | MIT | ✅ (nog geen 0.38) | Vergelijkbaar, met iets meer vrijheid voor eigen layout. Minder downloads. |

Ik raad **egui-notify** aan: één regel per melding, en de 14 plekken die nu `self.melding = Some(..)` zetten kun je via een helper laten lopen. Let op: er is nog geen release voor 0.38. Daarom: eerst toasts op 0.37, en de upgrade naar 0.38 pas als egui-notify bijgewerkt is. Als dat te lang duurt, is een eigen toast-stack met `egui::Area` ongeveer 60 regels.

### Iconen (in plaats van emoji)
| Crate | Versie | Licentie | 0.37 | Opmerking |
|---|---|---|---|---|
| **egui_material_icons** (hello_egui) | 0.9.0 voor 0.37 (0.10 → 0.38) | MIT (iconen Apache-2.0) | ✅ | Material Symbols als font. Constanten zoals `ICON_MAP`, `ICON_GROUP`, `ICON_RADIO`. Geschikt voor een militaire/tactische stijl. |
| egui-phosphor | 0.14 → egui 0.36, 0.15 → 0.38 | MIT/Apache | ⚠ geen 0.37 | Mooie, consistente set (regular/bold/fill). Bruikbaar na de upgrade naar 0.38. Op 0.37 kun je ook het TTF-bestand zelf laden en de icoonnamen als `&str` overnemen. |
| egui-remixicon | 0.34 → egui 0.34 | MIT/Apache | ⚠ | Loopt achter. Niet doen. |

Let op de grootte: een iconenfont maakt de wasm 0,3–1 MB groter. Phosphor en Material hebben feature flags om alleen één variant mee te nemen.

### Tabellen en lijsten
| Crate | Versie voor 0.37 | Licentie | 0.37 | Opmerking |
|---|---|---|---|---|
| **egui_table** (rerun) | 0.11.0 (0.12 → 0.38) | MIT/Apache | ✅ | Gevirtualiseerde tabel met vaste kopregel en kolommen, kolommen resizen, gegroepeerde kopregels. Beter dan `TableBuilder` bij veel rijen (Verbindingen, Commandopost-berichten, logs). Sorteren blijft je eigen code. |
| egui-data-table | 0.11 → egui 0.35 | "non-standard" licentie | ⚠ | Spreadsheet-achtig. Loopt achter en de licentie is onduidelijk. Niet gebruiken. |
| egui_virtual_list | 0.13.0 | MIT | ✅ | Lijsten met verschillende rijhoogtes, bijvoorbeeld de chat in Commandopost en de berichtengeschiedenis in terug.rs. |
| egui_infinite_scroll | 0.13.0 | MIT | ✅ | Pagina's laden tijdens het scrollen (oude berichten, logs). |
| egui_ltreeview | 0.10.0 | MIT | ✅ | Boomweergave. Bruikbaar voor Bestanden (datapakketten/mappen) en Team (team → spelers). |
| egui_json_tree | 0.18.0 | MIT/Apache | ✅ | JSON bekijken. Handig in de API-tab (antwoord van een endpoint) en voor ruwe CoT/EUD-details. |
| egui_dnd | 0.18.0 | MIT | ✅ | Slepen om te sorteren, bijvoorbeeld spelers tussen teams verplaatsen. |

### Formulieren en invoer
| Crate | Versie voor 0.37 | Licentie | 0.37 | Opmerking |
|---|---|---|---|---|
| egui_form | 0.11.0 | MIT | ✅ | Validatie (garde/validator) met foutmelding onder het veld. Geschikt voor Instellingen, de wizard en de spelers-bulkinvoer. |
| egui-file-dialog | 0.16.0 | MIT | ⚠ in de praktijk | Bestandskiezer voor desktop (std::fs). **Werkt niet zinvol op wasm.** Gebruik in de browser `<input type=file>` via web-sys of `rfd` (AsyncFileDialog werkt op wasm). |
| egui_autocomplete | 15.0 → egui 0.36 | MIT | ⚠ | Overbodig door de ingebouwde `CompletionPopup`. |
| egui-dropdown | 0.16 → egui 0.36 | MIT | ⚠ | Overbodig (`ComboBox` + `CompletionPopup`). |
| egui_double_slider | 4.0 → egui 0.36 | Apache-2.0 | ⚠ | Overbodig (`RangeSlider`). |
| egui-modal | 0.6 → egui 0.30 | MIT | ⚠ verouderd | Gebruik `egui::Modal`. |

### Markdown en grafieken
| Crate | Versie voor 0.37 | Licentie | 0.37 | Waar |
|---|---|---|---|---|
| egui_commonmark | 0.26.0 (0.27 → 0.38) | MIT/Apache | ✅ | Helpteksten en uitleg in de wizard en de API-tab. Markdown in commandopost-berichten en briefings in Team (speldag-uitleg). Wasm ok; zet de syntax-highlight-feature uit om de wasm klein te houden. |
| egui_plot | 0.38.0 (0.39 → 0.38) | MIT/Apache | ✅ | Grafieken: verbindingen over tijd, accu/RSSI van mesh-nodes, aantal berichten per dag (terug.rs), activiteit in een spraakkanaal. |

### Thema en uitstraling
| Crate | Versie | Licentie | 0.37 | Opmerking |
|---|---|---|---|---|
| catppuccin-egui | 5.7 → tot egui 0.33 | MIT | ⚠ | Loopt achter. De kleuren (Mocha) kun je wel met de hand overnemen in `Visuals`. |
| egui-theme-switch | 0.10.0 | MIT/Apache | ✅ (nog geen 0.38) | Een mooie geanimeerde schakelaar voor licht/donker/systeem. Codeberg. |
| egui_colors | 0.14.0 | MIT | ✅ | Palet genereren uit één accentkleur (Radix-schaal). Een snelle manier om een eigen huisstijl te maken, bijvoorbeeld olijf/tactisch groen. |
| egui-aesthetix, egui-thematic | — | onduidelijk / weinig gebruikt | ⚠ | Niet doen. |

### Animaties en asynchroon werk
| Crate | Versie voor 0.37 | Licentie | 0.37 | Opmerking |
|---|---|---|---|---|
| egui_animation | 0.14.0 | MIT | ✅ | Easing, collapse- en fade-animaties. Ingebouwd is er al `ctx.animate_bool`/`animate_value_with_time`, wat vaak genoeg is (paneel uitklappen, toasts). |
| egui_inbox | 0.14.0 | MIT | ✅ | Kanaal van callbacks naar de UI met automatische repaint. Lijkt op het eigen `Msg`-mechanisme van SkirmTAK, dus geen winst. |
| egui-async | 0.8.0 | MIT/Apache | ✅ | Laad- en foutstatus per request. Optioneel. |
| egui_suspense | 0.14.0 | MIT | ✅ | Spinner, fout en "opnieuw proberen" rond data die nog geladen wordt. Goed voor de "laden…"-staat per tab. |

### Node-editor (voor Flows)
| Crate | Versie | Licentie | 0.37 | Opmerking |
|---|---|---|---|---|
| **egui-snarl** | 0.13.0 (laatste, 26-11-2026) | MIT/Apache | ✅ (nog geen 0.38) | Generieke node-graph-editor: nodes, pins, draden, zoom/pan, serde, contextmenu's. Actief onderhouden en werkt op wasm. Het beste alternatief als je ooit een eigen flows-editor in egui wilt. |
| egui_node_graph / egui_node_graph2 | 0.0.0 (2022) / 0.7 (2024, egui ≤0.29) | MIT | ⚠ dood | Niet gebruiken. |
| egui_graphs | 0.33 → 0.38, 0.32 → 0.36 | MIT | ⚠ geen 0.37 | Netwerkgraaf (petgraph) en force layout. Geen editor, maar wel een mooie **Mesh-topologie** (nodes en links) voor de Mesh-tab na de upgrade naar 0.38. |

**Oordeel over Flows:** bouw de EdgeLinkd-editor **niet** opnieuw in egui-snarl. De Node-RED-achtige editor bestaat al als HTML met paletten, eigenschappen-dialogen per node, debugpaneel en deploy. Dat nabouwen kost weken en loopt daarna steeds achter op EdgeLinkd. egui-snarl is alleen interessant voor een **klein, eigen** "spelregels"-graafje (bijvoorbeeld "als een speler het veld verlaat → stuur een melding"), als je dat ooit native wilt.

## 4. HTML of iframe naast of over het egui-canvas (Flows-tab)

Drie opties, van eenvoudig naar mooi:

1. **Link of knop** "Flows openen ↗" die `/flows/` in een nieuw tabblad opent (`ui.hyperlink_to` of `web_sys::window().open_with_url_and_target`). Nul risico, en vandaag al te doen. Nadeel: je verlaat de app.
2. **Eigen iframe-overlay via web-sys** (werkt op 0.37):
   - Maak één `<iframe src="/flows/">` met `position:fixed`. Synchroniseer `left/top/width/height` elke frame met de `Rect` die je in de CentralPanel reserveert (`ui.available_rect_before_wrap()`, maal `pixels_per_point` → CSS px). Dat is gelijk aan CSS px wanneer de canvas het hele scherm vult.
   - Verberg de iframe (`display:none`) als een andere tab actief is of als er een egui-`Modal` of -`Window` open is. Een iframe ligt namelijk **boven** het canvas, en egui-popups vallen erachter.
   - Ongeveer 50–80 regels code. Extra web-sys-features: `HtmlIFrameElement` en `CssStyleDeclaration`.
   - Zelfde origin, dus geen CORS-probleem. Wel moet de server `X-Frame-Options`/CSP `frame-ancestors 'self'` toestaan voor `/flows/`.
3. **egui 0.38 `EmbeddedView` + `egui_webview` 0.3.0** (Rerun, MIT/Apache, 15-12-2026):
   - Officiële oplossing. Op het web is het een `<iframe>`, `EmbeddedViewPlacement::Below`: egui knipt een transparant gat en tekent popups, tooltips en schaduwen er gewoon **overheen**. eframe zet de pointer-events goed.
   - Vereist eframe/egui **0.38** en een transparante clear color. Het is nog jong (0.1 → 0.3 in twee weken), maar het is de toekomstvaste weg.
   - Andere optie: **hframe** 0.4.1 (2024, `egui >=0.25,<1`, MIT/Apache) met maskering. Sinds 2024 niet meer onderhouden en het gaat uit van een canvas over het hele scherm. Niet meer nodig nu EmbeddedView bestaat.

**Advies:** nu optie 1 (knop) plus eventueel optie 2 achter een schakelaar. Bij de upgrade naar 0.38 overstappen op `egui_webview`.

## 5. Voorstel in volgorde van impact/moeite

| # | Wat | Crate(s) | Impact | Moeite |
|---|---|---|---|---|
| 1 | **Toasts** in plaats van de meldingbalk onderaan: gestapeld, gekleurd, de layout verspringt niet meer | egui-notify 0.24 | hoog | ½ dag |
| 2 | **Bevestigingen en kleine dialogen als `egui::Modal`** (vraag, hernoemen, blokkeren) | ingebouwd | hoog (geen per-ongeluk-kliks) | ½ dag |
| 3 | **Linker navigatie** (`Panel::left`, inklapbaar tot een iconenbalk op smalle schermen) met groepen: *Veld* (Kaart, Commandopost, Team), *Spelers* (Spelers, Verbindingen, Certificaten, Bestanden), *Radio* (PMR, Mesh, Spraak, Video, Flows), *Beheer* (Instellingen, API), en onderaan Account. Statusbalk naar een smalle bovenbalk. Lost het probleem met de volle tabbalk op. | ingebouwd | hoog | 1 dag |
| 4 | **Iconen** in plaats van emoji in navigatie en knoppen | egui_material_icons 0.9 (of phosphor na 0.38) | middel-hoog (professionelere uitstraling) | ½–1 dag |
| 5 | **Tabellen** Spelers, Verbindingen en EUDs via `egui_extras::TableBuilder` of `egui_table`: vaste kopregel, klik om te sorteren (▲▼), zoekveld erboven, acties in een `⋯`-menu per rij | egui_extras 0.37 / egui_table 0.11 | middel-hoog | 1–2 dagen |
| 6 | **Flows-tab:** eerst een knop/link, daarna een iframe (web-sys) en uiteindelijk `egui_webview` | — / egui_webview (0.38) | middel | ½ dag (knop) – 1 dag (iframe) |
| 7 | **Dashboard-kaartjes** bovenaan de Kaart- of een nieuwe "Overzicht"-tab: aantal online spelers, actieve noodmeldingen, mesh-nodes, spraakkanaal, met sparklines | egui_plot 0.38 + `Frame::group` / egui_flex | middel | 1 dag |
| 8 | **Upgrade naar egui 0.38**: mooiere tabellen gratis, EmbeddedView, en Phosphor en egui_graphs worden bruikbaar (Mesh-topologie). Wachten op egui-notify en egui-snarl, of zolang een eigen toast gebruiken. | eframe 0.38, walkers 0.68 | middel | ½–1 dag |

Losse extra's: `egui_commonmark` voor helpteksten in de wizard, `egui_json_tree` in de API-tab, `egui_kittest` voor regressietests van de wizard, `DatePickerButton` in Team, en `global_theme_preference_buttons` in Account.

Af te raden: egui-modal, egui_node_graph(2), catppuccin-egui (verouderd), egui-data-table (licentie en verouderd), egui-file-dialog (geen wasm), egui_dock (te zwaar), en de Flows-editor zelf nabouwen in egui-snarl.

## 6. Schets van een opgeschoonde layout

```
┌──────────────────────────────────────────────────────────────────────┐
│ ▣ SkirmTAK  · Veld "De Kuil" ·            ● 12 online  ⚠ 1  ☾  patrick ▾│  ← Panel::top (smal)
├────────────┬─────────────────────────────────────────────────────────┤
│ VELD       │  Spelers                              [🔍 zoeken…] [+ ] │
│ 🗺 Kaart    │ ┌─────────────────────────────────────────────────────┐ │
│ 📣 Command… │ │ Naam ▲   │ Team  │ Rol   │ Laatst gezien │ Status│ ⋯│ │  ← TableBuilder/egui_table
│ 📅 Team     │ │ alpha-1  │ Rood  │ speler│ 2 min         │ ● on  │ ⋯│ │    vaste kopregel, sorteerbaar
│ SPELERS    │ │ bravo-2  │ Blauw │ medic │ 1 u           │ ○ off │ ⋯│ │
│ 👥 Spelers  │ └─────────────────────────────────────────────────────┘ │
│ 📡 Verbind. │                                                         │
│ 🔐 Certs    │                                     ┌───────────────────┐│
│ RADIO      │                                     │✓ speler toegevoegd││  ← egui-notify toasts
│ 📻 PMR  📶  │                                     └───────────────────┘│
│ 🎧 🎥 ⇄Flows│                                                         │
│ BEHEER  ⚙ 🔑│                                                         │
│ ─────      │                                                         │
│ 👤 Account  │                                                         │
└────────────┴─────────────────────────────────────────────────────────┘
  ↑ Panel::left met Material-iconen, inklapbaar tot ~48 px (alleen iconen + tooltip)
```

- **Overzicht/dashboard:** een rij kaartjes (`Frame::group` met afgeronde hoeken, groot getal, klein label, sparkline uit egui_plot): *Online*, *Noodmeldingen*, *Mesh-nodes*, *Spraak*, *Server-uptime*. Daaronder een kleine kaart en de laatste berichten.
- **Kaart:** het hele vlak, met de lagen- en meetknoppen als zwevende `Area` met iconen (zoals nu, maar met icoonknoppen).
- **Formulieren (Instellingen):** secties met `CollapsingHeader` en twee kolommen (label | veld) via `Grid`, validatiefout in rood onder het veld (egui_form), en een vaste balk "Opslaan / Annuleren" onderaan.
- **Dialogen:** `egui::Modal` voor bevestigingen. Grote werkvensters (bulk toevoegen, telefoon koppelen met QR) als `Modal` met een vaste breedte.
- **Flows:** de navigatie-item opent het iframe-vlak in de CentralPanel, met een kleine balk "↗ in nieuw tabblad openen".

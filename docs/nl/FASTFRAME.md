# FastFrame in SkirmTAK (`skirmtak-ui`)

Vanaf branch `sprint23-fastframe` gebruikt de webapp **`fastframe-ui` v0.20.0** en **`fastframe-ui-editor` v0.20.0** (MIT-licentie; bundelthema’s Apache-2.0, Lucide-iconen ISC).

## Wat is geïmplementeerd

1. **4 Looks en 30+ Kleurthema’s**
   - Keuze uit 4 looks: **FastFrame**, **Signal**, **shadcn** en **Studio**.
   - Eigen **SkirmTAK**-thema (amber op donker leisteen + heldere lichte variant) als standaard, plus alle 11 ingebouwde thema’s (`Neutral`, `Orange`, `Blue`, `Green`, `Violet`, `Rose`, `Cyan`, `Signal`, `Studio`, …) en alle 21 gebundelde presets (`Catppuccin`, `Gruvbox`, `Tokyo Night`, `Solarized`, `Everforest`, `Flexoki`, `Ayu`, `macOS Classic`, …).
   - Keuze uit **gekleurde iconen (standaard)** of **grijze/monochrome iconen** in **Account → Uiterlijk & Thema** (van invloed op navigatie, paginakoppen en rol-badges).
   - `Palet::van(ui)` en `Palet::van_ctx(ctx)` lezen live uit `fastframe_ui::tokens(ctx)`, zodat alle bestaande schermen automatisch meekleuren bij het wisselen van look, kleurthema of donker/licht/systeem-modus.
   - Keuze wordt lokaal opgeslagen in `Voorkeur` (`look`, `kleurthema`, `thema`) en is bereikbaar via **Account → Uiterlijk & Thema**.

2. **Code-editor (`fastframe-ui-editor`)**
   - **Instellingen → Scripts (Rhai):** regelnummers, syntaxkleuren (`Language::Rust`, geschikt voor Rhai), markering van de huidige regel, zoekbalk (`Ctrl+F` / `Cmd+F` met Nederlandse/Engelse labels), kopieerknop en een read-only uitvoerveld.
   - **API-explorer:** `code_blok` gebruikt `CodeEditor::readonly` met automatische taalherkenning (`JSON`, `Shell`, `TOML`, `Plain`) en kopieerknop.
   - **Live Query-Builder:** SurrealQL-voorbeeld wordt getoond in `CodeEditor::readonly`.

3. **UI-bouwstenen, breadcrumbs, carousel, combobox en mobiele verbetering**
   - Inlogknop, SOS-actieknoppen, themakiezer-knoppen en editor-werkbalk gebruiken `fastframe_ui::Button`.
   - `fastframe_ui::Breadcrumb` via `stijl::breadcrumb` in **Instellingen** (incl. *Scripts (Rhai)* en *Rollen & rechten*), **API-explorer**, **Documentatie** en **Account**.
   - `fastframe_ui::Carousel` drijft het **Wallboard** aan met pijlen, stippen-indicatoren, vloeiende wissels en automatische rotatie die pauzeert bij een actieve SOS-melding.
   - `fastframe_ui::Combobox::multiple` vervangt losse vinkjes in **Rollen & rechten** en het tekstveld voor **groepen / tags** per speler (met ondersteuning voor nieuwe aangepaste tags via `.create()`).
   - `fastframe_ui::Dialog` en `fastframe_ui::AlertDialog::destructive` vervangen `egui::Modal` bij de bevestigingsvraag (`vraag_venster`), **naam wijzigen**, **spelerkaart** en **Live Query-Builder**.
   - `fastframe_ui::DescriptionList` toont gestructureerde profiel- en accountgegevens in de **spelerkaart** en bij het uitklappen van een speler in **Spelers**.
   - `fastframe_ui::Form` (met `Field`, validatiemelding, `Combobox::multiple` voor groepen/tags en rol-icoon) vervangt de losse invulregel voor **Nieuwe speler aanmelden** in **Spelers**.
   - `fastframe_ui::GridLayout` maakt het desktop-dashboard op **Overzicht** sleep- en schaalbaar (12 kolommen) met automatische opslag in **`localStorage`** (`Voorkeur::overzicht_grid`) en een knop **↺ Indeling resetten**.
   - `fastframe_ui::Menu` geeft elke uitgeklapte spelerrij in **Spelers** een strak popup **⋯ Bewerken**-menu (ATAK/iTAK `.zip`, hernoemen, nieuw wachtwoord en destructief verwijderen).
   - `fastframe_ui::Message` + `fastframe_ui::Bubble` (`MessageAlignment::Start` / `End`) aligneren de **Commandopost-chat**: eigen berichten rechts in een primary-bubbel, berichten van anderen links met avatar, naam, kanaal en tijdstip.
   - **Spelers-kaartengrid** (`Kaarten` standaard / `Lijst` als keuze, opgeslagen in `localStorage`): team-/rolgekleurde banner met gecentreerde avatar, online-stip, publiek-icoon, meta-regel met **Spelerkaart** en **⋯ Bewerken** popup-menu, rol-badges, replica en bio-preview.
   - `fastframe_ui::Progress` (spinner + percentage + lineaire voortgangsbalk) toont live voortgang bij het **binnenhalen van PDOK-kaarttegels** in **Bestanden**, gevolgd door een groene voltooid-badge.
   - Kaarten, KPI-kaarten en toasts nemen de `radius` en kleuren van de actieve FastFrame-look over.
   - **Mobiel:** toast-meldingen staan op smalle schermen (`< 640 px`) boven de onderste navigatiebalk (`-76 px`) zodat ze geen knoppen meer bedekken.

## Voetafdruk (Linux x86_64)

- Gzipped wasm: `4.627.674` → `4.895.863` bytes (**+268 KB / +5,8%**).
- Serverbinary (standaard): `47.460.400` → `47.731.760` bytes (**+271 KB**).

## Rol-badges met icoon

`stijl::rol_badge(ui, rol)` en `stijl::rol_icoon(rol)` geven elke server- en veldrol een vast icoon en een bij het thema passende kleur:

- `server_admin` (kroon, accent), `admin` (schild met vinkje, blauw), `marshal` (vlag, groen), `team_lead` (ster, geel), `user` (gebruiker, neutraal), `kijker` (oog, zacht).
- Veldrollen: `Medic`, `Sniper`, `HQ`, `RTO`, `Forward Observer` en `K9`.

Gebruikt in Spelerslijst, Account, Rollen & rechten, Live Query-Builder en de rol-keuzelijst.

## Bewust ongemoeid gelaten

- Alleen `skirmtak-ui` gebruikt FastFrame; de serverbinary (`skirmtak`) blijft lichtgewicht en zonder extra GUI-afhankelijkheden.
- De `fastframe-fonts` dependency draait met `default-features = false` (geen extra gebundelde Inter-fontbloat in wasm).

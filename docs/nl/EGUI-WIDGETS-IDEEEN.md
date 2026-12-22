# `egui.rs` widget-ideeën voor SkirmTAK

> Stand: **overzicht** (22-12-2026). Allemaal ingebouwd in `egui`/`egui_extras` of puur `Painter` (geen extra zware crates).

| Widget | Status | Gebruik in SkirmTAK |
|---|---|---|
| **`DragAndDrop`** | **Gebouwd (`sprint11`)** | Spelers als kaartjes slepen tussen kolommen (*Blauw* / *Rood* / *Marshal* / *EHBO*) + Wallboard-dia's herschikken |
| **`ProgressBar`** | **Gebouwd (`sprint11`)** | Voortgangsbalk bij offline luchtfoto-download (z14–20) |
| **`zoom_factor` schaalknop** | **Gebouwd (`sprint11`)** | `90% / 100% / 125%` in *Mijn account* voor tablets en commandopost-tv's |
| **`CompletionPopup`** | Gepland | Autocomplete in Commandopost-chat (`@viper`, `@blauw`, `@hq`) |
| **Sparklines** | Gepland | Kleine live lijnen onder `ONLINE` en `MESH` op *Overzicht* + batterij/RSSI per LoRa-node |
| **`DatePickerButton`** | Gepland | Speeldag kiezen in *Team* in plaats van datum typen |
| **Visuele replay-tijdlijn** *(inspiratie: [whoisryosuke egui blog](https://whoisryosuke.com/blog/2023/getting-started-with-egui-in-rust/))* | Idee | Zoals een animatie-tijdlijn met `Painter` + `RectTransform`: gekleurde fase-blokken (`START`, `Ronde 1`, `ENDEX`), verticale strepen voor SOS/doel/foto's, en soepel slepen over de tijd |
| **3D-venster + `egui` zijbalken** *(Bevy / `wgpu`)* | Idee | Past bij het 3D-veld (Gaussian splatting met Brush): 3D-terrein in het midden, `egui`-zijpanelen voor spawns, doelen en replay |

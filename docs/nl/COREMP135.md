# CoreMP135 als draagbare demo-veldnode

> Stand: **draait live als concept** (22-12-2026)!

![Live uitgelezen 320×240 LCD-schermpje (/dev/fb1) van de CoreMP135 met het SkirmTAK-touchscreenmenu](../img/roadmap/coremp135-lcd.webp)

## Live resultaat (22-12-2026)

| Onderdeel | Binary | RAM (RSS) | Status |
|---|---|---|---|
| `skirmtak-demo.service` | 23 MB statisch `armv7` (`--no-default-features`) | **11,7 MB** | `active` (`:8085` web, `:8089` CoT TLS, `:8443` Marti, `:8446` Enroll, `:64738` Mumble) |
| `skirmtak-lcd.service` (`crates/skirmtak-lcd/`) | **426 KB** statisch `armv7` (`embedded-graphics` + `qrcode`) | **0,74 MB** | `active` (`/dev/fb1` 320×240 + `EP0110M09` touch: tabs **STATUS**, **QR**, **POORT**, **INFO**) |
| Totaal | ~23,4 MB | **~12,4 MB** | **321 / 441 MB RAM vrij** |

Het adres op het schermpje (QR-code, statuskaart, tab POORT) komt uit de omgeving: `SKIRMTAK_LCD_URL`
(bijv. `http://192.0.2.10:8085/`) en `SKIRMTAK_LCD_ADRESSEN` (bijv. `VPN=192.0.2.10,LAN=198.51.100.20`, maximaal
twee). Zonder die variabelen toont het het IP van de interface met de standaardroute. Voorbeeldunit met
`EnvironmentFile=-/etc/default/skirmtak-lcd`: `crates/skirmtak-lcd/skirmtak-lcd.service`.

Het idee: de M5Stack CoreMP135 meenemen naar speeldagen en demo's (bijvoorbeeld bij de organisatie) als
zelfstandige SkirmTAK-veldnode met een eigen touchscreen-menu op het ingebouwde LCD-scherm.

## Wat er al ligt

- **Hardware:** M5Stack CoreMP135 (`armv7` / STM32MP135, Debian).
  - Ingebouwd LCD-scherm: **`/dev/fb1`** (`fb_ili9342c`, 320×240, 16 bpp RGB565). `/dev/fb0` is HDMI/DPI (1280×720).
  - Touchscreen: **`/dev/input/event0`** (`EP0110M09`, FT6x36-compatibel).
- **Herbruikbare code (MIT):** in de `p2000`-repo van de maintainer (MIT) staan al werkende, kleine modules:
  - `src/fb.rs` (101 regels): RGB565-framebuffer-backend voor `embedded-graphics` op `/dev/fb1`.
  - `src/touch.rs` (82 regels): touch-lezer voor `EP0110M09`.
- **In SkirmTAK zelf:** `qrcode` zit al in `crates/skirmtak/Cargo.toml`, dus een QR-code voor ATAK/iTAK of
  koppellink op het 320×240-schermpje tekenen is heel eenvoudig.

## Bevindingen bij het cross-compilen naar `armv7-unknown-linux-musleabihf` (22-12-2026)

De eerste proefbuild liep op twee concrete punten vast:

1. **Nix-wrapper van `cargo-zigbuild`:** de wrapper zet de alleen-lezen Nix-store van zig vooraan in `PATH`,
   waardoor zig faalt op het aanmaken van `glibc/sysdeps/arm/arm-features.h` (`Permission denied`).
   - **Oplossing/workaround:** een schrijfbare kopie van zig in `~/.cache/zig-rw` en de gewrapte binary rechtstreeks
     aanroepen met `PATH=$HOME/.cache/zig-rw/bin:$PATH`.
2. **`rquickjs-sys@0.11.0` (via `edgelink-core` / feature `flows`):** levert geen voorgegenereerde bindings mee
   voor `armv7-unknown-linux-musleabihf`:
   ```
   error: couldn't find file .../rquickjs-sys-0.11.0/src/bindings/armv7-unknown-linux-musleabihf.rs
   ```
   - **Opties:**
     - **Snelste route voor de CoreMP135 (geverifieerd 22-12-2026!):** bouwen met `--no-default-features` (zonder `flows`).
       **Resultaat:** `target/armv7-unknown-linux-musleabihf/release/skirmtak`, **23 MB**,
       `ELF 32-bit LSB executable, ARM, EABI5 version 1 (SYSV), statically linked, stripped`.
       Nog niet op het apparaat zelf gedraaid (SSH-agent was niet geladen), maar de binary is klaar voor een proef.
     - **Met `flows`:** de `bindgen`-feature van `rquickjs-sys` aanzetten (vraagt libclang) of een upstream-binding
       toevoegen aan de fork `phendriksnl/edgelinkd`.

## Voorstel voor het touchscreen-menu (320×240)

Vier simpele schermen/tegels, groot genoeg om met één vinger aan te tikken:

1. **Status:** servernaam, online spelers, actieve SOS-teller (rood bij >0), uptime, IP/wifi.
2. **QR koppelen:** grote witte QR-code voor ATAK/iTAK of de demo-koppellink (`/koppel/...`).
3. **Demo-acties:** nep-spelers starten/stoppen (zoals `scripts/demo.py`), test-chat sturen, ENDEX/cease-fire-knop
   (met dubbele bevestiging).
4. **Netwerk / systeem:** LAN-IP, ZeroTier/VPN-IP (indien actief), PMR/Mesh-status, herstarten.

Volgende stap: SSH met key/agent testen naar de CoreMP135 en eerst `cargo zigbuild --release -p skirmtak --no-default-features --target armv7-unknown-linux-musleabihf` draaien.

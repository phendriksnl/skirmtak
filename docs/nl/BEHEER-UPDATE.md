# Onderhoudsrol (superadmin), ZeroTier-beheer en in-app updates

> Stand: **idee / ontwerp** (22-12-2026). Bouwt voort op [COMMANDO.md](COMMANDO.md) en [ZEROTIER-ZENOH.md](ZEROTIER-ZENOH.md).

## 1. `superadmin` / onderhoudsrol (transparant voor de organisatie)

Als je SkirmTAK neerzet bij een organisatie (zoals Balls and Arrows), wil je op afstand storingen kunnen oplossen
zonder dat elke vrijwilliger per ongeluk poorten, certificaten of netwerkinstellingen kan slopen — **én** zonder
stiekeme achterdeur.

| Wat | `veld_eigenaar` / `admin` | `superadmin` (onderhoud) |
|---|---|---|
| Spelers, teams, kanten, doelen, omroep, Flows | ✅ | ✅ |
| Server-config, poorten, TLS/CA, webhooks, MQTT | beperkt / verbergen | ✅ |
| **In-app software-updates** & herstart | melding zien | ✅ installeren / terugdraaien |
| **Diagnostiek** (logs, metrics, health, auditlog) | basis | ✅ volledig |
| **ZeroTier-beheerstatus** (IP, verbinding aan/uit) | aan/uit-schakelaar | ✅ bekijken |

**Belangrijke transparantie-regels:**
- **Opt-in en zichtbaar:** staat bij de organisatie in *Instellingen → Onderhoud* als duidelijke schakelaar
  (*"Beheer op afstand door de SkirmTAK-beheerder toestaan"*). De eigenaar kan het met één klik uitzetten.
- **Auditlog:** elke actie van een `superadmin` (inloggen, configwijziging, update, herstart) staat met tijd en
  gebruiker in het logboek.
- **Geen meelezen in privéchat zonder noodzaak:** focus op techniek, updates en storingen.

## 2. ZeroTier-verbinding voor beheer op afstand

- Draai ZeroTier naast SkirmTAK op de veldserver (bijv. mini-pc of Raspberry Pi bij Balls and Arrows).
- Alleen **SSH en de beheerpoort** (`:8080`, of een apart beheer-VLAN) zijn via het ZeroTier-netwerk bereikbaar.
- Geen poortforwarding nodig achter 4G/5G of op het netwerk van het veld.
- Voor gewone spelers verandert er niets: zij verbinden gewoon via de publieke voordeur (`4G` of veld-wifi).

## 3. In-app update-mechanisme (GitHub Releases + SHA256)

SkirmTAK is al één statische binary en heeft al `restart_self()` (`exec` met dezelfde argumenten):

1. **Controleren (1× per dag of handmatig):** `GET https://api.github.com/repos/phendriksnl/skirmtak/releases/latest`
   → vergelijk tag met `CARGO_PKG_VERSION`. (Ook uitschakelbaar in `[web]` voor offline velden!)
2. **Melding in de UI:** subtiele badge in *Overzicht* en *Instellingen*: *"SkirmTAK v0.1.5 beschikbaar (jij draait v0.1.4)"*
   met release notes-link.
3. **Download & controle (alleen `superadmin` / `admin`):**
   - Kies automatisch `skirmtak-x86_64`, `skirmtak-aarch64` (of `armv7` zonder Flows).
   - Haal `SHA256SUMS` op en controleer de **SHA256-hash** (later uitbreidbaar met **minisign**-handtekening!).
4. **Veilig vervangen & terugvallen:**
   - Huidige binary kopiëren naar `<bin>.vorig`.
   - Nieuwe binary atoom verplaatsen (`rename`) naar `<bin>` en `chmod 755`.
   - `restart_self()` aanroepen.
   - Start de nieuwe versie niet goed op? Eén commando (of automatische watchdog) zet `.vorig` terug.
5. **Eerlijke noot:** voor offline velden en Docker/NixOS-installaties staat automatisch updaten standaard **uit**;
   daar toont de app hooguit een melding.

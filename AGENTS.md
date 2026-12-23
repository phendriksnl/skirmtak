# Branch `ian`: Ians proeftuin voor SkirmTAK

Branch `ian` is voor **Ian**, teamgenoot van Patrick bij het airsoftteam
PewPatrol. Hier werkt Ian zijn ideeën voor SkirmTAK uit. Praat Nederlands met hem, leg keuzes in gewone taal uit
(Ian hoeft geen Rust-ontwikkelaar te zijn) en denk mee vanuit de speldag: wat heb je op het veld nodig?

## Waar je draait
- Ian werkt als Linux-gebruiker `ian` op Patricks werkplek, via https://opencode-ian.barfu.nl (Kanidm-login, groep
  `skirmtak_dev`). Zijn checkout: `~/projecten/skirmtak` (branch `ian`). Patrick (gebruiker `deck`) werkt in
  `~/projecten/skirmtak-ian`. Deze omgeving is bewust afgeschermd: geen sudo, geen homelab-geheimen, en het interne
  netwerk is dicht. Alleen internet en de uitrol naar de testserver werken. Probeer dat niet te omzeilen; heb je meer
  nodig, vraag het Patrick.

## Spelregels
- **Alleen op branch `ian` werken** (een groot idee mag op een zijbranch `ian-<onderwerp>`, vanaf `ian`).
- **Pushen:** `git push` gaat naar `origin` (`/srv/git/skirmtak-ian.git`). Die accepteert alleen `ian` en `ian-*`, en
  zet die binnen een paar seconden door naar GitHub (eerst gecontroleerd met gitleaks). `main` bijwerken en mergen
  doet Patrick, eventueel met cherry-picks.
- De repo is **publiek** (github.com/phendriksnl/skirmtak). Zet geen wachtwoorden, tokens, telefoonnummers of
  persoonsgegevens van spelers in commits.
- Niet aankomen: prod `app.pewpatrol.nl` en beta `beta.pewpatrol.nl`. Ian kan daar ook niet bij; zijn sleutel mag
  alleen zijn eigen testserver bijwerken.
- Ideeën die nog geen code zijn: zet ze in `docs/nl/IDEEEN-IAN.md` (kort: wat, waarom op het veld, hoe testen).

## Eigen testserver: https://ian.beta.pewpatrol.nl
- Draait de binary uit deze branch als dienst `skirmtak-ian` op CT 147 (naast beta, met eigen data en config).
- **Uitrollen:** `scripts/deploy-ian.sh` (tests, webapp, statische binary, daarna uitrollen; de eerste keer duurt het
  bouwen lang, daarna ±5 min). Start de nieuwe versie niet, dan zet de server zelf de vorige terug.
  Alleen uitrollen: `--geen-bouw`. Vorige versie terug: `--terug`. Logs: `--logs [n]`. Versie: `--status`.
- Inloggen in de webapp: `ian` (rol `server_admin`; wachtwoord van Patrick) en `patrick`.
- ATAK/iTAK: server `ian.beta.pewpatrol.nl`, CoT TLS **28089**, inschrijven **28446**, Marti 28443, Mumble **28738**.
  Een verbindingspakket of QR maak je in de webapp (Spelers → koppelen). Dit is een andere CA dan beta en prod.

## Het project in het kort
- `crates/skirmtak`: de server (CoT/TAK, Marti, CA, Mumble, MQTT, Meshtastic, PMR, web-API).
- `crates/skirmtak-api`: gedeelde types en **vertalingen** (elke UI-tekst moet een Engelse vertaling hebben, anders faalt een test).
- `crates/skirmtak-ui`: de webapp (egui → WebAssembly), ingebakken in de server.
- Meer lezen: `README.nl.md`, `docs/nl/OVERDRACHT.md` (actuele stand, roadmap en ideeën), `docs/nl/ARCHITECTUUR.md`,
  `docs/nl/HANDLEIDING.md`.
- Snel testen: `cargo test -p skirmtak -p skirmtak-api`. Webapp lokaal: `cargo run -p skirmtak-ui -- http://127.0.0.1:8080`.

## Branch bijwerken met `main`
`git fetch github && git merge github/main` (op `ian`; remote `github` is alleen om op te halen). Bij conflicten:
eerst aan Ian uitleggen wat er botst.

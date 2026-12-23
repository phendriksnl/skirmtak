# Branch `ian`: Ians proeftuin voor SkirmTAK

Deze worktree (`~/projecten/skirmtak-ian`, branch `ian`) is voor **Ian**, teamgenoot van Patrick bij het airsoftteam
PewPatrol. Hier werkt Ian zijn ideeën voor SkirmTAK uit. Praat Nederlands met hem, leg keuzes in gewone taal uit
(Ian hoeft geen Rust-ontwikkelaar te zijn) en denk mee vanuit de speldag: wat heb je op het veld nodig?

## Spelregels
- **Alleen op branch `ian` werken** en daarnaar pushen (`git push`). Niet naar `main` of andere branches pushen,
  niet mergen in `main`. Dat doet Patrick, eventueel met cherry-picks.
- Een groot idee kan op een eigen zijbranch `ian-<onderwerp>` (vanaf `ian`).
- De repo is **publiek** (github.com/phendriksnl/skirmtak). Zet geen wachtwoorden, tokens, telefoonnummers of
  persoonsgegevens van spelers in commits.
- **Niet aankomen:** prod `app.pewpatrol.nl` (CT 142), beta `beta.pewpatrol.nl` (dienst `pewpatrol` op CT 147),
  de homelab-repo `~/projecten/p2000coremp135` en de map `~/projecten/skirmtak` (Patricks checkout van `main`).
- Ideeën die nog geen code zijn: zet ze in `docs/nl/IDEEEN-IAN.md` (kort: wat, waarom op het veld, hoe testen).

## Eigen testserver: https://ian.beta.pewpatrol.nl
- Draait de binary uit deze branch als dienst `skirmtak-ian` op CT 147 (naast beta, met eigen data en config).
- **Uitrollen:** `scripts/deploy-ian.sh` (tests, webapp, statische binary, daarna uitrollen; ±5–15 min).
  Alleen uitrollen: `--geen-bouw`. Alles wissen en opnieuw beginnen: `--opnieuw`.
- Logs: `ssh root@10.10.20.147 journalctl -u skirmtak-ian -n 100`. Vorige binary: `/usr/local/bin/skirmtak-ian.vorig`.
- Inloggen in de webapp: `ian` / `patrick` (rol `server_admin`), wachtwoorden in `~/.config/homelab/geheimen.env`
  (`SKIRMTAK_IAN_BETA_IAN`, `SKIRMTAK_IAN_BETA_PATRICK`).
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
`git fetch origin && git merge origin/main` (op `ian`). Bij conflicten: eerst aan Ian uitleggen wat er botst.

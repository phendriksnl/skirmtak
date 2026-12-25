# CLAUDE.md / AGENTS.md: SkirmTAK

Instructions for AI agents (Claude Code, opencode, …) and for people working here.
`AGENTS.md` is a symlink to this file.

## In one paragraph

SkirmTAK is a complete TAK server (ATAK, iTAK, WinTAK) in one statically linked Rust binary, built for airsoft teams:
CoT over TCP/TLS with client certificates, a built-in CA and enrollment, Marti API, SQLite storage, and optional
modules (Mumble, MQTT broker, Meshtastic/MeshCore gateways, PMR446 receiver, federation, Node-RED-style flows). The
web command post is egui compiled to WebAssembly and embedded in the server. Licence MIT OR Apache-2.0.
Overview: `README.md` (English) and `README.nl.md`; design: `docs/ARCHITECTURE.md`.

## Language and style

- `README.md`, `docs/*.md`, the website and the web app are **English**; `docs/nl/` holds the Dutch versions plus
  Dutch-only working docs (handover, sprints, log). Code comments, identifiers and many log lines are **Dutch**;
  follow what the file already uses.
- Every UI text lives in `crates/skirmtak-api/src/i18n/` and needs an English translation; the test `alles_vertaald`
  fails otherwise.
- Rust edition 2021, stable toolchain (no `rust-toolchain.toml` or `flake.nix` in this repo). Shared dependencies go
  in `[workspace.dependencies]` of the root `Cargo.toml`. `wasm-bindgen` is pinned to `=0.2.129`; the CLI must match.
- Keep the licence clean: no BSL/GPL dependencies in the main workspace (see `experiments/surrealdb-poc/README.md`).

## Hard rules

1. **This repository is public** (GitHub). Never commit internal IP addresses, homelab hostnames, container numbers,
   SSH targets, local home-directory paths, personal names, e-mail or phone numbers of players, passwords, tokens or
   references to secret files. Use `example.org` / `tak.example.org` and RFC 5737 addresses in docs and tests.
2. **Other sessions and people work here.** Before you start: `git pull --ff-only` and check the branch with
   `git rev-parse --abbrev-ref HEAD`. Active branches include `main`, `ian` (a teammate's playground; do not commit
   there unless asked), `drone`, `surrealdb`, `berichtstromen`, `flows` and many `sprintNN-*`. Ideas get an
   `idee/<id>` branch (see `docs/IDEA-TREE.md`).
3. Do not commit, push, tag or publish a release unless explicitly asked. Never deploy to a live server from here.
4. Copyrighted material stays out of git: printed field maps (`kaarten/velden/*/veldkaart.png`), the test captures in
   `crates/skirmtak/tests/skirm/`, Meshtastic GPL dictionaries (see `.gitignore` and the README licence section).
5. Changing user-facing behaviour means updating the English doc in `docs/` **and** its Dutch twin in `docs/nl/`.
6. Do not run heavy builds (`scripts/build.sh`, release/wasm builds) in parallel with other builds.

## Map

| Path | What |
|---|---|
| `crates/skirmtak` | the server: `main.rs` (CLI `init`/`serve`), `hub.rs` (in-process routing), `cot.rs`/`takproto.rs`/`stream.rs`, `tls.rs`/`ca.rs`, `marti.rs`, `web.rs` (axum API + embedded web app), `db.rs` (SQLite), `mumble/`, `mesh/`, `meshcore.rs`, `pmr/`, `mqtt.rs`, `federatie.rs`, `flows.rs`, `drone.rs`, `redqueen.rs`, … |
| `crates/skirmtak/Cargo.toml` | features: `flows` (default), `iroh`, `zenoh`, `rhai` |
| `crates/skirmtak-api` | types shared by server and web app, and all translations (`src/i18n/`) |
| `crates/skirmtak-ui` | web app (egui → wasm): `app.rs` + `app/` tabs, `kaart.rs`, `wizard.rs`, `i18n.rs`; `web/index.html` |
| `crates/skirmtak-lcd` | small touchscreen status display (embedded-graphics); not a workspace member |
| `experiments/` | separate workspaces: `mobile-poc`, `surrealdb-poc` |
| `kaarten/` | Dutch airsoft fields (OpenStreetMap) and field kits |
| `deploy/` | systemd unit, Docker/Kubernetes/Unraid templates, Wireshark Lua dissector |
| `Dockerfile`, `docker-compose.yml` | container image around the prebuilt binaries in `dist/` |
| `scripts/` | `build.sh`, `rooktest.sh` (end-to-end smoke test), `meshcore-e2e.sh`, `flows-ui.sh`, `idea-tree.py`, `demo.py`, `georef/` |
| `site/` | skirmtak.com and roadmap; `site/build.sh` renders `docs/*.md` with pandoc into `site/public/` |
| `docs/` | English docs (`GUIDE.md`, `ARCHITECTURE.md`, `API.md`, …), `idea-tree.json` → `IDEA-TREE.md` |
| `docs/nl/` | Dutch docs; current state in `OVERDRACHT.md`, shared session log in `LOG.md` (newest on top) |

## Build, test, deploy

```sh
cargo test -p skirmtak -p skirmtak-api               # unit tests, including the translation check
scripts/rooktest.sh                                  # end-to-end: real TLS, enrollment, CoT routing, revocation
cargo run -p skirmtak-ui -- http://127.0.0.1:8080    # web app natively against a local server
nix shell nixpkgs#wasm-bindgen-cli_0_2_129 -c scripts/build.sh   # tests + wasm + static musl binaries in dist/
scripts/build.sh --snel                              # x86_64 only; --slim: without flows
site/build.sh                                        # website (needs pandoc)
```

`scripts/build.sh` needs the `wasm32-unknown-unknown` target, `cargo-zigbuild` with zig, and optionally `wasm-opt`.
The flows editor assets are produced by `scripts/flows-ui.sh` (git-ignored). Releases are GitHub releases with
`skirmtak-x86_64`, `skirmtak-aarch64` and `SHA256SUMS`; teams deploy those themselves.

## Check before you are done

```sh
cargo test -p skirmtak -p skirmtak-api
cargo clippy --workspace --all-targets
git diff --stat   # only intended files; no internal addresses, names or secrets
```

If you touched the server's network paths, also run `scripts/rooktest.sh`. Add a short entry to `docs/nl/LOG.md`
for notable work, without secrets or personal data.

# Flows: build your own integrations (Node-RED style, inside SkirmTAK)

> Status: **experimental**, on the `flows` branch. Not in a release yet. See the roadmap at the end.

SkirmTAK has a built-in flow engine and editor: [EdgeLink](https://github.com/oldrev/edgelinkd), a
reimplementation of [Node-RED](https://nodered.org) in Rust (Apache-2.0). You drag blocks in the browser, press
**Deploy**, and the flow runs inside the SkirmTAK server. You don't need Node.js, Docker or a second service.

Examples of what you can build:

- someone calls "medic" in ATAK → switch on a lamp or siren (HTTP, MQTT, serial);
- an objective is captured → update a scoreboard, post to Discord, tell Home Assistant;
- every 15 minutes → send a chat "15 minutes left" to all phones;
- a Meshtastic tracker leaves the field boundary → alert the game control in Mumble and ATAK.

## Using it

1. Log in to the web app as an **admin** and open the **🔀 Flows** tab. (Viewers can't see it, because flows
   can contain passwords.) You can also open `https://<server>/flows/` in its own browser tab.
2. Build a flow. To talk to SkirmTAK, use the **mqtt in / mqtt out** nodes with a broker node pointing to the
   built-in broker: host `127.0.0.1`, port from `[mqtt] listen` (for example 1883), user = an admin account or
   any name with an **API token** as password.
3. Press **Deploy**. The flows are saved in `<data_dir>/flows/flows.json` and the engine restarts them right away.

### SkirmTAK topics (prefix `skirmtak`, see [API.md](API.md))

| Direction | Topic | Payload |
|---|---|---|
| out | `skirmtak/position/<uid>`, `skirmtak/marker/<uid>`, `skirmtak/drawing/<uid>` | JSON event |
| out | `skirmtak/chat`, `skirmtak/emergency`, `skirmtak/pmr`, `skirmtak/client/connected` … | JSON event |
| in | `skirmtak/cmd/chat` | `{"text": "…", "target": {"type": "all"}}` or plain text |
| in | `skirmtak/cmd/marker`, `skirmtak/cmd/emergency`, `skirmtak/cmd/delete`, `skirmtak/cmd/mesh`, `skirmtak/cmd/cot` | see API.md |
| out | `skirmtak/cmd/result` | `{"cmd": "chat", "ok": true}` or an error |

Tested: a function node builds a chat, `mqtt out` sends it to `skirmtak/cmd/chat`, every phone gets it as
GeoChat, and the flow sees it come back on `skirmtak/chat`.

### Settings

```toml
[flows]
enabled = true      # default
file = ""           # empty = <data_dir>/flows/flows.json
```

A flows file that can't be loaded doesn't stop the TAK server: it is moved to `flows.json.broken-<time>` and
the engine starts with an empty flow.

### Notes on EdgeLink

- EdgeLink supports most core Node-RED nodes (inject, function with JavaScript via QuickJS, change, switch,
  template, delay, trigger, join/split, csv/xml/yaml/json, file, exec, mqtt, http, tcp/udp, websocket …).
  Coverage per node: <https://oldrev.github.io/edgelinkd/en/specs/>.
- Community nodes from npm (`node-red-contrib-…`) **don't work**: EdgeLink runs nodes in Rust, not Node.js.
- Flows exported from a normal Node-RED sometimes need small fixes. EdgeLink is strict about types (for example
  `"port": 1883` instead of `"1883"`) and wants 16-character hex ids. Flows made in the built-in editor are fine.
- The editor has no login of its own. SkirmTAK only lets admins through to `/flows/`. HTTP-in nodes therefore
  also sit behind the admin login for now.

## How it is built in

```
skirmtak (one binary)
├── web app (egui/wasm)  ── tab Flows = <iframe src="/flows/">
├── axum web server
│   └── /flows/*  ── admin check ── edgelink-web router (Node-RED admin API + editor files)
├── edgelink-core engine  ── runs flows.json, nodes in Rust, function node in QuickJS
└── MQTT broker  ◄── mqtt in/out nodes (127.0.0.1)
```

- **Code:** `crates/skirmtak/src/flows.rs` (server, feature `flows`, on by default) and
  `crates/skirmtak-ui/src/app/flows.rs` (tab).
- **Editor files:** the Node-RED editor (HTML/JS/CSS, about 38 MB) is packed as a zstd tar of about 7 MB and
  embedded in the binary with `include_bytes!`. At startup it is unpacked once to
  `<data_dir>/flows/ui-<hash>/`. Make the archive with `scripts/flows-ui.sh` before you build. It downloads the
  pinned EdgeLinkd release and checks its SHA256. `scripts/build.sh` does this for you.
- **EdgeLink source:** our fork <https://github.com/phendriksnl/edgelinkd>, branch `skirmtak`, pinned by
  commit in `crates/skirmtak/Cargo.toml`. Our patches there are small and meant for upstream:
  - `paths::set_ui_static_dir()` / `EDGELINK_UI_STATIC_DIR`: let an embedding program decide where the editor
    files are.
  - `RedSystemSettings::load()` merges a partial `[web]` table over the defaults, and `telemetryEnabled` (SkirmTAK
    sets it to `false`, so the editor never asks about or does update checks).
  - `editorTheme.tours`: SkirmTAK switches off the welcome tour and sets the title to "SkirmTAK Flows".
- **Without flows:** `cargo build -p skirmtak --no-default-features`.

### Working on EdgeLink locally

```bash
git clone -b skirmtak https://github.com/phendriksnl/edgelinkd ../edgelinkd
git -C ../edgelinkd submodule update --init --depth 1 3rd-party/node-red
mkdir -p .cargo && cat >> .cargo/config.toml <<'EOF'
[patch."https://github.com/phendriksnl/edgelinkd"]
edgelink-core = { path = "../edgelinkd/crates/core" }
edgelink-web = { path = "../edgelinkd/crates/web" }
EOF
```

(`.cargo/` is not in git.) When a patch is done, push it to the fork, update the `rev` in
`crates/skirmtak/Cargo.toml`, and offer it upstream as a pull request.

## Roadmap: everything in one static binary

The goal is one file per CPU (x86_64, aarch64) that is statically linked (musl), runs everywhere, and needs
nothing next to it.

| Step | Status |
|---|---|
| EdgeLink engine + editor API inside the server, `/flows/` behind the admin login | ✅ works (branch `flows`) |
| Editor files embedded in the binary, unpacked at start | ✅ |
| Tab **Flows** in the web app (iframe) | ✅ first version |
| Static musl build for x86_64 and aarch64 with `cargo zigbuild` (QuickJS is C, rustls/ring) | ✅ x86_64 (52 MB) and aarch64 (49 MB), both `statically linked` |
| Editor files served straight from memory instead of unpacking (patch in edgelink-web) | ⏳ |
| Build the editor from source (Node.js 22 only at build time, via nix) instead of the release download | ⏳ |
| SkirmTAK nodes in the palette: `skirmtak in` (events), `skirmtak chat`, `skirmtak marker`, `skirmtak alert`: no MQTT knowledge needed | ⏳ |
| Example flows (medic → siren, objective → scoreboard, timer chat, geofence alert), loadable from the tab | ⏳ |
| Single login: user and flow rights from SkirmTAK, also for HTTP-in nodes (public endpoints opt-in) | ⏳ |
| Flows in the backup/export and in federation (field node ↔ central) | ⏳ |
| egui 0.38 `EmbeddedView` (`egui_webview`) instead of our own iframe code, so egui popups draw over the editor | ⏳ |
| Upstream: offer our EdgeLink patches as pull requests | ⏳ |

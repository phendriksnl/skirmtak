# SkirmTAK · Interne berichtstromen: review en migratiepad

Stand: 24 december 2026 (branch `opruim-2026-12`). Alleen broninspectie, geen metingen of belastingproef. H1, H3 en M1
zijn na de review in de code nagelopen en bevestigd; de overige regelnummers kunnen intussen verschoven zijn.
Paden relatief aan `crates/skirmtak/src/`. Bouwt voort op `docs/nl/ARCHITECTUURRAPPORT-2026-12.md`; de besluiten
daarin blijven staan: één binary, Tokio, SQLite. Ook "geen centrale wachtrij voor audio/tegels" en "geef modules
alleen de diensten die ze gebruiken in plaats van `Arc<App>`" komen uit dat rapport.

## Stand van de bouw (24 december 2026, branch `berichtstromen`)

Gemeten met `NULMETING_DIR=… cargo test --release -p skirmtak hub_nulmeting -- --ignored --nocapture`, databasebestand
op ZFS, p95 van één `Hub::publish`:

| Clients | Vóór | `synchronous=NORMAL` | + posities gebundeld |
|---:|---:|---:|---:|
| 150 | 4.163 µs | 34 µs | 9 µs |
| 300 | 8.486 µs | 32 µs | 17 µs |

| Stap | Status | Test |
|---|---|---|
| 0 meten | klaar: nulmeting ook met databasebestand | `hub_nulmeting` |
| 1 M1 afmelden | klaar: kick, intrekken en achterstand lopen via `Hub::verwijder` | `verwijderen_meldt_af` |
| 2 H3 openbaar meekijken | klaar: één begrensde `Vertraging` per kijker | `vaste_vertraging_en_bovengrens` |
| 3 SQLite | klaar: `synchronous=NORMAL`, `busy_timeout` | nulmeting |
| 4 H1 posities | klaar: laatste stand per uid, elke seconde één transactie; callsign/team meteen | `posities_gebundeld` |
| 5 M4 Argon2 | klaar: `Db::verify_los` en `spawn_blocking` (TAK, web, Mumble, Marti, video) | bestaande tests |
| 6 M2 `Lagged` | klaar: `Events::volg` leest bij voor SSE, webhooks en MQTT; alle achterstanden in `skirmtak_lagged_total` | `volger_leest_bij_na_achterstand` |
| 7 klassen | klaar: `hub::blijvend` | via federatietest |
| 8 H2 federatie | klaar: `Uitgang` per koppeling; volle blijvende rij verbreekt met reden en spaart op | `trage_wan_houdt_de_lus_niet_op` |
| 9 TAK-clients/MQTT | **open**: verandert gedrag op telefoons; eerst bèta-proef van 1–8 | — |
| 10 afsluiten | klaar: posities en historie wegschrijven (max. 3 s), flows-token geannuleerd | `historie_wacht_leeg` |
| 11 kleine opruimers | klaar: L1, L2, L3, L5, `haversine_m` naar `cot.rs`. Open: `do_chat`/`send` uit `web.rs`, L4, L6–L8 | bestaande tests |

**Ontwerp voor stap 9.** `Hub::register` geeft een `Ontvanger` terug in plaats van `mpsc::Receiver`: een
`Mutex<Uitgang<Arc<str>>>` plus `Notify`. `publish` zet posities als vervangbaar (sleutel uid), de rest als
blijvend; alleen een volle blijvende rij verbreekt de verbinding. `stream.rs` leest via `ontvanger.volgende().await`.
Op de bèta eerst naast de huidige rij meten hoe vaak een client nu wordt verbroken (`connection removed`, reden
`lagging`).

## (a) Kaart van de berichtenstromen

```mermaid
flowchart LR
  subgraph Bronnen
    TAK[stream.rs TCP/TLS<br/>verwerk()] ; WEB[web.rs send/do_chat<br/>REST, gpsd, team, mqtt-cmd, sos]
    FEDIN[federatie koppel() rx] ; MESH[mesh/mod.rs ontvangst]
    MAV[mavlink, scripts]
  end
  TAK & WEB & FEDIN & MESH & MAV -->|"Hub::publish (sync)"| HUB((Hub))
  HUB -->|"identify → db.upsert_eud (sync, elke SA)"| DB[(SQLite<br/>1 conn, std Mutex)]
  HUB -->|"sos_ontvang (sync)"| DB
  HUB -->|"mpsc 2000/client, try_send,<br/>vol → client weg"| CL[TAK-clients + federatie-client]
  HUB -->|"Store mpsc 10.000, try_send, drop+teller"| ST[spawn_store → spawn_blocking insert_cots] --> DB
  HUB -->|"notices broadcast 4096"| N{{Notice}}
  HUB -->|"firehose broadcast 4096"| F{{Envelope}}
  N --> WS[web live_socket → mpsc 1024 → WebSocket]
  N --> EVT[events::spawn → Events::emit] -->|"broadcast 4096 + ringbuffer 2000"| E{{Ev}}
  N --> RHAI[scripts on_emergency → mpsc 128]
  E --> SSE[/api/events SSE/] & WH[webhook: mpsc 1000 → spawn_blocking ureq] & MQ[mqtt::Broker::event → route → mpsc 2000/sessie try_send]
  F --> FEDOUT[federatie koppel: Frame mpsc 4096 → WS] & OPSP[federatie opsparen VecDeque] & MESHF[mesh forward → prio-queue 30] & MC[meshcore feed]
  MQ -->|"msh/* : broadcast 1024"| MESHMQ[mesh via MQTT]
  MQ -->|"cmd: mpsc 256"| CMD[opdracht → web::do_chat → Hub::publish]
  PMRT[[pmr thread]] -->|"broadcast 256 audio"| MUM[mumble pmr_brug] ; PMRT -->|hub.notify| N
  MUM -->|"std::mpsc UNBOUNDED ZendPakket"| PMRTX[[pmr-tx thread]]
```

Hoofdlijn: alles wat CoT is, gaat synchroon door `Hub::publish` (`hub.rs:200`). Daarna waaiert het uit via drie
mechanismen met elk een ander drop-beleid: per-client mpsc (verbreken), twee broadcasts (stil overslaan bij
`Lagged`) en de historie-rij (drop + teller). `Events` is een tweede bus die van `notices` afgeleid is
(`events.rs:180-193`); MQTT, SSE en webhooks hangen aan die tweede bus, federatie/mesh/meshcore aan de firehose.

### Het `App`-struct (`main.rs:65-102`)
21 velden: config, `db`, `ca`, `hub`, `pmr`, `mesh`, `meshcore`, `kaarten`, `mumble`, `events`, `mqtt`, `blok`,
`evenement`, `gasten`, `ingest`, `welkom_gehad` (std Mutex), `restart`/`restart_needed`, `shutdown` (watch).
Vrijwel elke module krijgt `Arc<App>`. Rechtstreekse kruisaanroepen tussen modules (geen bus ertussen):

| Aanroeper | Roept aan | Opmerking |
|---|---|---|
| `redqueen.rs:206`, `:118` | `crate::web::haversine_m`, `web::HQ_UID` | Geometrie zit in de HTTP-module |
| `team.rs:454`, `mqtt.rs:595`, `web.rs:2032` | `crate::web::do_chat` | `do_chat` doet `db.euds()` (volledige tabel) per chat naar callsign (`web.rs:877`) |
| `gpsd.rs:64` | `crate::web::send` | Publiceren via de HTTP-module |
| `events.rs:9`, `team.rs:10`, `ingest.rs` | `web::{Auth, Admin, err, bad}` | Extractors; acceptabel |
| `stream.rs:66`, `stream.rs:47` | `meshcore::Gateway::replay/receive` | Transport kent gateway |
| `mesh/mod.rs:56` | krijgt `Hub` + `mqtt::Broker` | Al een smalle handle — goed voorbeeld |
| `federatie.rs:242` | `hub.register`, `hub.subscribe`, `app.mumble`, `video::*`, `db.sync_user` | Eén functie van ~250 regels met 8 select-armen |

## (b) Bevindingen

**Hoog**

H1. **Database-schrijfactie per positie in het synchrone publiceerpad.** `Hub::publish` roept bij élke SA van een
verbonden toestel `identify` aan (`hub.rs:205-206`; `is_sa` = contact+`a-`+group, `cot.rs:143`), niet alleen de
eerste. `identify` doet `db.upsert_eud` (`hub.rs:315`) via één `Arc<Mutex<Connection>>` (`db.rs:145-147,199`) op
de Tokio-workerthread. WAL zonder `PRAGMA synchronous=NORMAL` (`db.rs:13`; geen `synchronous` in de hele crate)
= standaard FULL, dus mogelijk een fsync per autocommit. Elke andere databasegebruiker (86× `app.db.` in
`web.rs`, `stream.rs:45,62`, `sos.rs`) wacht op dezelfde mutex en blokkeert zo ook een workerthread. Bij 50
posities/s op eMMC/SD (veldserver) is dit het waarschijnlijkste knelpunt. Niet gemeten; `hub_nulmeting`
(`hub.rs:478`) gebruikt `Db::memory()` en meet dit dus niet.

H2. **Federatie: stil verlies van chat/SOS bij achterstand.** `koppel` leest de firehose en doet
`tx.send(f).await` binnen de select-arm (`federatie.rs:310`). Is de uitgaande rij (4096, `:544/:791`) vol
(trage WAN), dan staat de hele lus stil: geen inkomende frames, geen ping-afhandeling, geen `hub_rx`. De firehose
loopt dan uit (4096) en `Lagged` wordt alleen gelogd (`:314`) — ook chats, SOS en verwijderingen gaan weg, die
volgens het rapport nooit weg mogen. Tegelijk loopt de hub-wachtrij van de federatieclient (2000, `"*"`-groep,
`:244`) vol, waarna de hub de koppeling verwijdert en de lus meldt "disconnected by the admin" (`:302`) — een
misleidende melding. `opsparen` (`:138`) slaat `Lagged` geheel stil over.

H3. **Openbaar meekijken: één taak per bericht per kijker.** `live_socket` start voor elke zichtbare notice een
`tokio::spawn` met `sleep(delay_s)` (`web.rs:1994-1996`); standaard `public_delay_s = 300`
(`skirmtak-api/src/lib.rs:577`). Bij 50 posities/s ≈ 15.000 gelijktijdige taken met JSON-string per kijker, die
blijven leven nadat de socket sluit. Onbegrensd geheugen- en taakgebruik door een publiek, niet-ingelogd eindpunt.

**Midden**

M1. **Verbroken clients krijgen geen afmelding.** `kick_user` (`hub.rs:161-168`), `kick` en het verwijderen van
achterlopende clients (`hub.rs:279-282`) halen de client uit de map. Daarna roept `stream.rs` `hub.unregister(id)`
aan, maar `remove` geeft dan `None` (`hub.rs:138`): geen `Notice::Disconnected` en geen
`set_eud_connected(false)` (`hub.rs:143`). Webapp, events/MQTT en de `euds`-tabel tonen zo'n toestel als
verbonden tot herstart.

M2. **`Lagged` wordt per afnemer verschillend en meestal stil afgehandeld.** Stil `continue`: `federatie.rs:138`,
`mesh/mod.rs:765` (SOS/chat naar LoRa), `events.rs:360` (SSE), `mumble/mod.rs:971`, `web.rs:2277`. Alleen log:
`events.rs:189` (dan missen ook MQTT/SSE/webhooks die events definitief, ze krijgen nooit een id), `mqtt.rs:653`,
`scripts.rs:88` (`on_emergency`!), `web.rs:1969-1973` (live WS zonder snapshot-modus loopt gewoon door). Webhooks
tellen het (`events.rs:286`). SSE kan herstellen: de ringbuffer `Events::since` bestaat al (`events.rs:122`).

M3. **Drie drop-beleiden voor dezelfde soort afnemer.** TAK-client vol → verbreken (`hub.rs:275`); MQTT-sessie vol
→ stil droppen + globale teller (`mqtt.rs:214`); Mumble vol → `let _ = try_send` (`mumble/mod.rs:426`, 11×); hub
`send_to` vol → `let _ =` (`hub.rs:184`, o.a. pong en replay). Geen onderscheid tussen positie (vervangbaar) en
chat/SOS. Alleen `mesh` (`mesh/mod.rs:266-283`: prioriteit, sleutel-vervanging, max 30) en de historie-store
(`hub.rs:400-409`, tellers) hebben een expliciet beleid — die zijn het voorbeeld.

M4. **Argon2 op async workers.** `db.verify` (Argon2, tientallen ms) synchroon in async: `stream.rs:144`
(`<auth>`), `mumble/mod.rs:451`, `web.rs:308,436`, `marti.rs:44`. MQTT doet het wél goed (`mqtt.rs:388`). Een paar
gelijktijdige logins houden workers bezet; de DB-lock zelf is dan al los (`db.rs:358-365`).

M5. **Afsluiten is abort, geen afronden.** `main.rs:480-484`: `shutdown.send(true)`, direct `abort_all()`, 2 s
`shutdown_timeout`. Alleen `scripts`, `mavlink`, `iroh`, `zenoh` luisteren naar `shutdown`. Los
gespawnd zonder handle: `pmr_brug` (`main.rs:457`), `team::achtergrond` (`:463`), `gpsd` (`:465`),
`events::spawn` + webhooks, `mqtt::spawn` (5 taken), `federatie::spawn`, `mesh.spawn`, `spawn_store`
(`hub.rs:430`) — de historie-batch in de rij gaat bij herstart verloren. Flows krijgt een `CancellationToken` die
nooit geannuleerd wordt (`main.rs:440`). OS-threads `pmr`, `pmr-tx`, `mesh-lezen/schrijven`, `luchtfoto-*` hebben
geen stopsignaal (`pmr/mod.rs:262,696`, `mesh/mod.rs:1016,1035`, `veldkit.rs:172`); bij `exec`-herstart
(`main.rs:499`) is dat onschuldig, bij tests en een nette stop niet.

M6. **SOS-opslag zonder terugkoppeling en zonder garantie.** `sos_ontvang` draait synchroon in `publish`
(`hub.rs:290-293`); een fout wordt alleen gelogd en het bericht gaat tóch uit. Dat is bewust "eerst afleveren",
maar de afzender/marshal ziet niet dat opslag mislukte (sluit aan bij rapport §05).

**Laag**

L1. `stream.rs:74`: `unbounded_channel` voor protocolberichten; in de praktijk ≤ 2 per verbinding, maar een client
die herhaald `t-x-takp-q` stuurt (`:169`) vult hem zonder grens. Bounded(8) volstaat.
L2. `mumble/mod.rs:221`: `std::sync::mpsc::channel()` (onbegrensd) Mumble → `pmr-tx`-thread. Tijdens
`connect_timeout` (3 s, `pmr/mod.rs:726`) of schrijf-timeout loopt spraak op en wordt later afgespeeld.
`sync_channel(~50)` met drop-oudste past beter bij spraak.
L3. `hub.rs:209-211`: `clients.write()` op elk bericht alleen voor `messages_in += 1`; serialiseert alle publishers.
`AtomicU64` in `ClientInfo`-wrapper lost dat op.
L4. `hub.rs:339-349`: `replay_to` houdt `latest.write()` vast tijdens het versturen van de hele replay (en neemt
daarbinnen `clients.read()`). Lockvolgorde is overal latest → clients, dus geen deadlock, wel blokkade van alle
`publish`-aanroepen tijdens een replay.
L5. `db.rs:187-189` `met()` doet `lock().unwrap()` (panic bij vergiftigde mutex), `c()` (`:199`) herstelt. Eén
beleid kiezen.
L6. Globale statics als verborgen gedeelde staat: `federatie.rs:83` `LINKS`, `team.rs:312`, `video.rs:24`,
`update.rs:31`, `plugins.rs:25`/`ideeen.rs:21` (`SLOT`, std Mutex rond bestand-I/O in async handlers).
L7. `redqueen.rs:136`: `spawn_blocking` zonder handle/limiet (wel 15 s rate-limit per verbinding);
`Session::new` leest bij elke TCP-verbinding synchroon `redqueen.toml` (`redqueen.rs:76`).
L8. `main.rs:571` housekeeping: `pmr::prune` (map doorlopen) synchroon in async.

Geen gevonden: locks die over een `.await` heen gehouden worden (alle std-guards zijn statement-tijdelijk of in
een blok vóór de await, bv. `events.rs:252-271`), crossbeam, `oneshot`.

## (c) Voorgesteld doelmodel (alleen wat de code rechtvaardigt)

1. **Hub blijft de router, maar zonder I/O.** `publish` doet alleen routering en geheugenstaat. Toestel-upserts en
   `connected`-wijzigingen gaan als bericht naar een **DB-schrijftaak** (bounded mpsc, coalescen per uid:
   laatste-wint, batch per 250 ms in één transactie, in `spawn_blocking`). Breid de bestaande `spawn_store`
   (`hub.rs:425`) uit tot die schrijver; het patroon en de tellers bestaan al.
2. **Twee klassen berichten, expliciet getypeerd** op de bestaande `Envelope`: `Vervangbaar` (posities, markers,
   status — sleutel = uid) en `Blijvend` (chat, SOS/intrekking, verwijdering, `b-t-f`). De classificatie bestaat
   al verspreid (`federatie.rs:117-120` `bewaren`, `events.rs:136-160`, mesh `prio`). Eén functie in `hub.rs`.
3. **Per-afnemer-uitgang met beleid per klasse** (één klein type, `Uitgang`, gebruikt door TAK-client, MQTT-sessie,
   federatie, mesh): vervangbaar = laatste-wint per uid (map + notify, zoals `mesh::enqueue`); blijvend = bounded rij,
   bij vol de verbinding als achterlopend markeren en een herstel-/snapshotsignaal sturen in plaats van stil droppen.
   Geen nieuwe centrale wachtrij; audio (Mumble/PMR) en tegels blijven op hun eigen routes.
4. **`Lagged` betekent altijd "herstel nodig"**: SSE leest bij uit `Events::since`; live-WS stuurt snapshot opnieuw;
   federatie stuurt `latest_all()` + opgespaarde blijvende berichten opnieuw. Elke `Lagged` telt in `metrics.rs`.
5. **Federatie als actor**: `koppel` splitsen in lees-, schrijf- en hub-taak met een eigen `FederatieHandle`
   (status, stop) i.p.v. `static LINKS` + `Arc<App>`; schrijfkant met de `Uitgang` uit punt 3 zodat een trage WAN
   de leeskant niet blokkeert. Dezelfde handle-vorm voor MQTT (`Broker` is al bijna zo) en mesh (krijgt al alleen
   `Hub`+`Broker`).
6. **Afsluiten**: één `CancellationToken` (tokio-util zit al in de build voor flows) + `TaskTracker`/`JoinSet` in
   `serve`; eerst annuleren, dan max. 5 s wachten op DB-schrijver en historie-store om te flushen, pas daarna
   `abort_all`. Threads krijgen een `AtomicBool`/channel-close. `shutdown: watch` kan daarmee vervallen.
7. **`App` versmallen geleidelijk**: nieuwe of herschreven modules krijgen een `Deps`-struct met alleen
   `Hub`/`DbSchrijver`/`Events` die ze gebruiken. Geometrie (`haversine_m`) en `send`/`do_chat` verhuizen uit
   `web.rs` naar een `bus`/`cot`-helpermodule. Geen grote big-bang: `Arc<App>` blijft voor Axum-handlers.

Bewust **niet** voorgesteld: externe broker, `DashMap` (contentie is niet aangetoond; eerst L3 oplossen), een
connection pool (eerst I/O uit het hete pad; daarna eventueel een tweede *lees*-verbinding in WAL).

## (d) Gefaseerd migratiepad

Elke stap is los te mergen en houdt het bestaande gedrag naar ATAK/iTAK gelijk.

| # | Stap | Bestanden | Verificatie |
|---|---|---|---|
| 0 | **Meten**: `hub_nulmeting` uitbreiden met een bestands-DB (tempdir) en tellers voor DB-wachttijd (`Instant` rond `c()`), `Lagged`-tellers in `metrics.rs`. | `hub.rs`, `db.rs`, `metrics.rs` | `cargo test hub_nulmeting -- --ignored --nocapture` vóór/na; p95/p99 noteren voor 30/150/300 |
| 1 | M1 fixen: `unregister` ook notice/`set_eud_connected` laten doen als de client al door kick/lag weg was (bijv. `kick` zet een vlag i.p.v. remove, of `removed`-set). | `hub.rs` | Nieuwe unittest: register → kick → unregister ⇒ `Notice::Disconnected` ontvangen, `euds.connected=0` |
| 2 | H3 fixen: openbare vertraging via één `VecDeque<(Instant, String)>` per socket + `sleep_until` van het oudste item, begrensd (bv. 10.000, oudste posities eruit). | `web.rs:1990-2000` | Test met `tokio::time::pause()`: 1.000 notices ⇒ 1 taak, aflevering na `delay_s`; geheugen begrensd |
| 3 | `PRAGMA synchronous=NORMAL` (WAL-aanbevolen) + `busy_timeout`. | `db.rs:13` | Stap-0-meting met bestands-DB; rooktest; herstarttest dat SOS-taken blijven |
| 4 | H1: `upsert_eud` alleen bij eerste SA of bij wijziging callsign/team/apparaat synchroon; lat/lon/last_seen via de (uitgebreide) store-taak, coalesced per uid. | `hub.rs:300-335`, `hub.rs:425-447`, `db.rs:411` | Unittest: 100 SA's van één uid ⇒ ≤ 1 sync-upsert; `euds` na flush actueel. Stap-0 p99 moet dalen |
| 5 | M4: `db.verify` in `spawn_blocking` op de 5 plekken (patroon van `mqtt.rs:388`). | `stream.rs`, `mumble/mod.rs`, `web.rs`, `marti.rs` | Bestaande tests; handmatige login ATAK/Mumble/web op beta |
| 6 | M2 (goedkoop deel): SSE bij `Lagged` bijlezen uit `Events::since(hoogste)`; live-WS bij `Lagged` altijd snapshot opnieuw (of verbreken zoals in snapshot-modus); `scripts.rs:88` en `events.rs:189` tellen. | `events.rs`, `web.rs`, `scripts.rs` | Test: broadcast met capaciteit 4 forceren (constante injecteerbaar maken), 10 events ⇒ SSE levert alle 10 |
| 7 | Klassificatiefunctie `soort(&Event) -> Vervangbaar|Blijvend` in `hub.rs`; `federatie::bewaren`, events en mesh gebruiken hem. Puur refactor. | `hub.rs`, `federatie.rs`, `events.rs`, `mesh/mod.rs` | Tabeltest met voorbeeld-CoT (chat, SOS, cancel, delete, SA, marker, b-t-f) |
| 8 | H2: federatie-schrijfkant ontkoppelen: firehose → eigen `Uitgang` (vervangbaar laatste-wint, blijvend bounded); bij `Lagged` of volle blijvende rij: herstelronde (`latest_all` + opsparen). Federatieclient niet meer via `hub.register` voor detectie, of zijn queue wel leeglezen. Juiste reden loggen. | `federatie.rs:242-500` | Integratietest met twee `koppel`-uiteinden over in-memory mpsc, schrijfkant gepauzeerd: na hervatten geen chat/SOS kwijt, posities alleen laatste stand |
| 9 | `Uitgang` hergebruiken voor TAK-clients en MQTT-sessies (M3); `send_to`-drops tellen. | `hub.rs`, `mqtt.rs:200-219`, `stream.rs:74-101` | Bestaande `groepen_en_privé`/`replay`-tests + nieuwe: trage client krijgt laatste positie per uid en álle chats, of wordt verbroken met reden |
| 10 | M5: `CancellationToken` + `TaskTracker` in `serve`; store/DB-schrijver flushen bij annuleren; threads stopsignaal; flows-token koppelen. | `main.rs:395-485`, `hub.rs`, `pmr/mod.rs`, `mesh/mod.rs` | Test: N historie-rijen in de rij, cancel ⇒ alle N in DB. Handmatig: `systemctl restart` op beta, `cot`-telling klopt |
| 11 | Kleine opruimers: L1, L2, L3, L5, verplaatsen `haversine_m`/`send`/`do_chat` uit `web.rs` (helpt ook de geplande opsplitsing van `web.rs`). | div. | `cargo test` (alle tests blijven slagen), `cargo clippy` |

Volgorde-advies: 0 → 1/2/3 (snel, laag risico, direct veldwinst) → 4/5 → 6/7 → 8 (grootste veldwaarde voor de
koppel-demo uit het rapport) → 9/10. Stap 8 en 9 zijn de enige die gedrag zichtbaar veranderen; laat ze eerst op
beta naast de oude route tellen (rapport §04 "Overgang").

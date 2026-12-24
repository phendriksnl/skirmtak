# SkirmTAK op SurrealDB (branch `surrealdb`)

Deze branch vervangt SQLite als opslag door een **ingebakken SurrealDB** (SurrealKV op schijf). Het blijft één
binary zonder aparte databaseserver. Proefinstantie: <https://surrealdb.beta.pewpatrol.nl>.

> **Licentie.** De SkirmTAK-code in deze branch blijft `MIT OR Apache-2.0`. De crate `surrealdb` valt onder de
> **Business Source License 1.1** (geen open source). Een binary uit deze branch bevat SurrealDB en valt daarmee
> ook onder de BSL-voorwaarden van SurrealDB: gebruik is toegestaan, behalve SurrealDB zelf aanbieden als
> databasedienst. `main` blijft op SQLite en volledig MIT/Apache.

## Wat er anders is

- `crates/skirmtak/src/db.rs`: SurrealQL in plaats van SQL. De publieke `Db`-API is gelijk gebleven en
  synchroon: elke aanroep draait op een eigen Tokio-runtime van de database. Alle queries lopen achter één slot,
  zoals bij de ene SQLite-verbinding. `Db::vast()` houdt dat slot over meerdere queries vast (lezen, beslissen,
  schrijven). `Db::sql/rijen/rij/doe` voeren SurrealQL uit met `$variabelen` uit een JSON-object.
- Record-id's zijn de natuurlijke sleutels: `users:⟨romeo⟩`, `certs:⟨serial⟩`, `euds:⟨uid⟩`, `skirms:12`,
  `profielen:['romeo', '*']`, `skirm_stemmen:[12, 'romeo']`. Oplopende nummers komen uit `fn::volgend('<tabel>')`.
  CoT-records zijn `cot:<n>` met een teller in het geheugen.
- Groepen zijn een lijst (geen komma-tekst meer), JSON-velden zijn echte objecten en booleans echte booleans.
- De database staat in `data/skirmtak.surreal/` (map, naast het oude `skirmtak.db`). SurrealKV zet er een exclusieve
  lock op: de CLI (`skirmtak user add`, `import-sqlite`) werkt alleen als de server **gestopt** is.
- `rusqlite` blijft alleen voor het MBTiles-formaat van kaartpakketten (ATAK verwacht SQLite-bestanden) en voor
  de import.

## Nieuwe mogelijkheden

| | Hoe | API |
|---|---|---|
| **Live queries** | `LIVE SELECT` op een tabel, doorgegeven als Server-Sent Events | `GET /api/live/{tabel}` (o.a. `euds`, `sos_taken`, `checklists`, `skirms`, `speler_status`) |
| **Geo** | `euds.pos` en `cot.pos` zijn GeoJSON-punten; `geo::distance` | `GET /api/geo/euds?lat=52.529&lon=5.5287&straal=300` |
| **Graaf** | `users -> lid_van -> groepen` en `users -> bezit -> euds`, bijgehouden bij elke wijziging | `GET /api/graaf`, `GET /api/graaf/{groep}` |
| **Wijzigingssignalen** | Live queries samengevoegd tot seintjes per 400 ms, zonder inhoud; voor elke ingelogde gebruiker | WebSocket `GET /api/live/wijzigingen?tabellen=sos_taken,checklists` |
| **SOS dichtbij** | SOS-taak bewaart toestel en positie; geo-query op verbonden spelers binnen 5 km | `GET /api/sos/{id}/dichtbij` (spelleiding) |

In de webapp (`crates/skirmtak-ui/src/app/live.rs`):

- **Live verversen:** de webapp houdt één WebSocket op `/api/live/wijzigingen` open en haalt na een seintje alleen
  dat onderdeel opnieuw op (via de gewone API, dus met de gewone rechten). SOS-taken verschijnen direct; pollen is
  nog een vangnet (30 s in plaats van 5 s).
- **SOS-paneel:** per taak een knop *Op de kaart* en de dichtstbijzijnde spelers met afstand; klikken volgt die speler.
- **Teamgraaf** (Spelers → *Teamgraaf*): groepen met leden en hun toestellen, groen = verbonden; klik op een toestel
  toont het op de kaart.
| **Recordlinks** | stemmen en rijders verwijzen met `skirm: skirms:12`; een skirm komt met stemmen en rijders in één query | intern (`team.rs`) |

Alles vraagt een beheerders- of kijkersaccount. In de browser werkt de sessiecookie ook voor `EventSource`:

```js
new EventSource('/api/live/euds').addEventListener('wijziging', e => console.log(JSON.parse(e.data)));
```

## Van SQLite naar SurrealDB

```sh
systemctl stop skirmtak
skirmtak --config skirmtak.toml import-sqlite /pad/naar/skirmtak.db [--cot-dagen 7] [--overschrijf]
```

De import leest de SQLite-database alleen (read-only) en zet elke tabel over. Daarbij krijgen lat/lon een
GeoJSON-punt, krijgen stemmen en rijders een recordlink, en worden de graafranden en tellers opnieuw opgebouwd.
Verbindingsstatus van apparaten begint op `false`. De CA, certificaatbestanden en uploads staan niet in de database:
neem `data/ca`, `data/bestanden` enz. zelf mee als dat nodig is.

## Testen en uitrollen

```sh
cargo test --locked -p skirmtak --no-default-features   # snel, zonder Flows
cargo test --locked -p skirmtak
```

Uitrollen naar de proefinstantie gaat met een script in de (privé) homelab-repo.

De eerste build duurt lang (SurrealDB compileert ~10 minuten) en de binary wordt fors groter.

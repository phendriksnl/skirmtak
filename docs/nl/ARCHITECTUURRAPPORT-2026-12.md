# SkirmTAK · Architectuur en productkoers

## 01 / De volgende grote stap

**Beslisrapport · 22 december 2026 · bronstand `7123cc4` · Sprints 1–20**

> Kies als volgende mijlpaal één volledige speeldag die ook bij wegvallend bereik goed verloopt. Laat twee teams koppelen, laat een marshal een melding bevestigen en toon na herstel aantoonbaar de juiste kaart en openstaande meldingen.

SkirmTAK heeft al veel van de benodigde onderdelen. De grootste winst zit nu in de afspraken ertussen. Een parser die een koppelcode begrijpt, een open verbinding en een team dat daadwerkelijk updates ontvangt, zijn drie verschillende toestanden. Dat onderscheid moet zichtbaar worden in de hele keten, tot op de telefoon.

### Drie besluiten voor de komende ontwikkelperiode

| Besluit | Wat het oplevert | Wat we uitstellen |
|---|---|---|
| Behoud één Rust-programma, Tokio en SQLite. Geef elk onderdeel een afgebakende taak. | Eenvoudige installatie op een veldserver en minder gekoppelde wijzigingen. | Microservices, een externe broker en een databasewissel. |
| Maak herstel na uitval onderdeel van het product. | De spelleiding ziet wat actueel is, wat ontbreekt en wie iets heeft opgepakt. | Nieuwe transportsystemen zonder bewezen veldbehoefte. |
| Gebruik Android als eerste tweede client van dezelfde kern. | Dezelfde tijdregels, berichtformaten en herstellogica op telefoon en server. | Een volledige ATAK-vervanger, iOS, geïntegreerde spraak en BLE in de eerste proef. |

### Releaseadvies

**Houd `v0.1.14` klein.** Herstel de reproduceerbaarheid van de build, de vertaaltest en de omschrijving van experimentele functies. Controleer publicatievoorkeuren, voer de bestaande rooktest uit en oefen terugzetten op beta. Zet de grotere veldproef vervolgens op een apart ontwikkelspoor richting een mogelijke `0.2`. Versienummers zijn voorstellen.

### Wat dit rapport wel en niet vaststelt

Lokale broninspectie, Git-historie, afhankelijkheden en tests. Productie `v0.1.13` en beta `483566c` zijn overgenomen uit de overdracht. Geen live inspectie, belastingproef, controle op fysieke telefoons, juridische beoordeling of meting van accuduur. Alle streefwaarden verderop zijn voorstellen. Er is geen release of uitrol uitgevoerd.

## 02 / Wat de metingen laten zien

De hoofdomgeving bestaat uit server, gedeelde API en webapp. De LCD-app staat apart. In `crates/` staan **31.920 regels Rust in 77 bestanden**, inclusief commentaar, witregels en tests. De losse mobiele proef valt buiten die telling.

| Onderdeel | Rustregels | Bestanden | Belangrijkste observatie |
|---|---:|---:|---|
| Server | 19.402 | 44 | `web.rs` telt 2.274 regels. Er zijn 178 tekstuele `.route(`-aanroepen verspreid door de server. |
| Webapp | 9.221 | 23 | `app.rs` bevat 4.392 regels, bijna 48% van de UI. |
| Gedeelde API | 2.873 | 9 | Bestaande basis voor gedeelde berichttypen en vertalingen. |
| LCD | 424 | 1 | Goed afgebakende client voor kleine hardware. |

In de laatste 60 commits veranderde `app.rs` in **22** commits en `web.rs` in **21**. Dit zijn afzonderlijke tellingen met mogelijke overlap. De combinatie van omvang én wijzigingsfrequentie maakt deze twee bestanden betere kandidaten voor opsplitsing dan bijvoorbeeld de grote radiomodules. Regelaantallen alleen zeggen weinig over kwaliteit.

### Tests opnieuw uitgevoerd

| Lokale controle met `--locked` | Uitslag | Betekenis |
|---|---|---|
| Server standaard | 75/75 | Standaardfeatures, inclusief Flows. |
| Server zonder standaardfeatures | 75/75 | Servercode zonder Flows getest; geen nieuwe releasebinary gebouwd. |
| Server met `rhai` | 76/76 | Eén extra scripttest; geen automatische gebeurtenisketen bewezen. |
| `skirmtak-api` | **2/3** | `i18n::tests::alles_vertaald` meldt 144 ontbrekende teksten. |
| `skirmtak-ui` voor wasm32 | Geslaagd | Typecontrole; schermgedrag en laadtijd nog te meten. |
| `experiments/mobile-poc` | 3/3 | Lokale logica; geen netwerk- of apparaattest. |

De serverreeksen overlappen. Ze optellen levert een misleidend testtotaal op. De controles gebruikten de bestaande lokale lockfiles. **Een aparte schone export van HEAD faalt** bij `cargo metadata --offline --locked`: drie workspaceversies staan in Git nog op `0.1.12`, lokaal op `0.1.13`. De mobiele lockfile staat lokaal buiten Git.

Bronnen: `Cargo.toml`, `crates/*/Cargo.toml`, `Cargo.lock`, `skirmtak-api/src/i18n/mod.rs:237`. Bestandspaden hierna zijn relatief aan `crates/skirmtak/src/`, tenzij anders vermeld.

## 03 / Waar de architectuur nu knelt

**Sterke basis.** `Hub` deelt XML via `Arc<str>`, begrenst wachtrijen en bewaart de laatste stand. SQLite draait in WAL-modus en de historie wordt in groepen weggeschreven. `Events` heeft al een buffer en volgnummers. De bestaande Prometheus-uitvoer en de rooktest zijn goede aanknopingspunten voor de volgende stap.

### Volg één positie door de server

1. `Hub::publish` verwerkt een positiebericht. Bij een eigen positiebericht van een verbonden toestel roept `identify` rechtstreeks `db.upsert_eud` aan. De database gebruikt één gedeelde verbinding achter een mutex. Een drukke database kan hier de verwerking ophouden. De wachttijd is nog onbekend.
2. De hub vergelijkt voor elk bericht alle verbonden clients met de bestemming. Bij een volle of gesloten uitgaande wachtrij verwijdert hij de client. De grens is 2.000 berichten per client. Een trage client kan daarmee achterlopen zonder dat de andere clients hoeven te wachten.
3. Als historie aanstaat, probeert de hub een kopie in een rij van 10.000 te plaatsen. Het resultaat wordt genegeerd. De schrijver verwerkt maximaal 256 rijen per batch. Ook het resultaat van individuele inserts en de commit is niet zichtbaar bij de aanroeper.
4. De webapp volgt `Notice`. Externe afnemers kunnen een tweede pad via `Events` gebruiken. Bij achterstand gaat de live WebSocket na een logmelding door. Het scherm heeft daarmee geen bewijs dat zijn stand nog volledig is.

> Het capaciteitsrisico is een hypothese. De ontbrekende terugmelding bij mislukte opslag en de afhandeling van achterstand zijn direct in de code te zien. Er is geen vastgesteld productie-incident.

### Waarom dit uitmaakt

Voor 150 toestellen met elke drie seconden een positie ontstaan gemiddeld 50 inkomende posities per seconde. In één gedeelde groep zijn dat maximaal **7.450 afleveringen per seconde** aan de andere 149 toestellen, exclusief browsers en koppelingen. Bij 300 zijn het 29.900. Dit is rekenwerk, geen benchmark. Meet eerst hoeveel tijd naar routering, uitvoeren van SQL en verzenden gaat.

### Nog een onderscheid: stoppen en afronden

`main.rs` verstuurt een stopsignaal en roept direct `abort_all()` aan voor de taakgroep. Er draaien ook losse taken. De runtime krijgt twee seconden voor afsluiting. De eerdere Tokio-audit beoordeelde onder andere locks rond `await`; dat zegt weinig over volledig weggeschreven rijen bij een herstart.

Bronnen: `hub.rs:188–310,373–384`, `db.rs:13,118,383,435–447`, `events.rs:83–124,180–191`, `web.rs:1747–1772`, `main.rs:453–475`, `metrics.rs:23–57`.

## 04 / Doelarchitectuur: één programma met duidelijke grenzen

**Houd de installatie eenvoudig.** Begin met Rust-modules in de bestaande server. Maak een aparte crate zodra een tweede client de code echt gebruikt. Laat de bestaande HTTP- en TAK-formaten tijdens de overgang intact.

```text
ATAK / iTAK       Web / Android       Sensoren / veldserver
     |                  |                       |
     +-------- omzetting naar getypeerde berichten --------+
                            |
                 spelregels en zichtbaarheid
                            |
         +------------------+------------------+
         |                  |                  |
    actuele stand     meldingenlogboek    optionele historie
    per object        + bevestigingen     en terugkijken
         |                  |                  |
         +---------- gefilterde weergaven -----+
                     kaart / API / koppelingen
```

| Onderdeel | Eigen verantwoordelijkheid | Eerste stap in de code |
|---|---|---|
| Protocol | CoT, TAK-protobuf, tijden, verlopen van berichten. | Karakteriseer `cot.rs` en `takproto.rs` met gedeelde voorbeeldberichten. Houd XML waar nodig ongewijzigd beschikbaar. |
| Speeldag | Team, kant, regels, melding en afhandeling. | Maak de beslisfuncties in `evenement.rs` onafhankelijk van Axum en opslag. |
| Routering | Verbindingen en aflevering per bestemming. | Laat `Hub` de bestaande clients bedienen; haal toestelopslag uit het directe verzendpad. |
| Opslag | Transacties, bewaartermijnen, migraties en foutterugmelding. | Introduceer één begrensde schrijver voor toestelupdates. Houd kritieke meldingen apart van optionele historie. |
| Weergaven | Kaart, chat en meldingen per toegestane doelgroep. | Gebruik dezelfde selectieregels voor beginsituatie, live updates en herstel. |
| Integraties | Flows, Rhai, MQTT en federatie. | Laat elke koppeling een eigen begrensde rij en gemeten achterstand krijgen. |

### Grenzen aan de verbouwing

Maak geen centrale wachtrij waar ook audio, kaarttegels en alle sensordata doorheen moeten. Spraak heeft baat bij korte vertraging; een kaarttegel kan opnieuw worden aangevraagd. Behoud die aparte routes. Geef een nieuwe module alleen de diensten die hij gebruikt in plaats van overal `Arc<App>` door te geven.

**Overgang:** laat eerst een nieuwe kaartweergave lokaal naast de oude meerekenen. Vergelijk met synthetische gegevens de objecten, zichtbaarheid en verwijderingen. Schakel daarna één betaclient om. Laat alleen het bestaande pad daadwerkelijk berichten uitsturen tot de vergelijking slaagt.

## 05 / Ontwerp voor haperend bereik

Het belangrijkste productbesluit is welke informatie vervangen mag worden en welke informatie een blijvend resultaat vereist. Eén generieke offlinewachtrij geeft daar geen passend antwoord op.

| Informatie | Bij achterstand | Na opnieuw verbinden |
|---|---|---|
| Positie | Bewaar per object de nieuwste geldige positie voor de live kaart. | Verwijder verlopen punten. Lever een actuele stand, zonder een oude route versneld af te spelen. |
| Chat | Begrens op aantal, bytes en ouderdom. Geef elk bericht een eigen ID. | Ontdubbel en toon wat nog wacht. Waarschuw als een bericht is verlopen. |
| SOS en intrekking | Leg een overgang duurzaam vast met meldings-ID en volgnummer. Toon een opslagfout direct. | Herstel open meldingen en hun laatste toestand. Een oude herhaling mag een afgehandelde melding niet heropenen. |
| Verwijdering | Bewaar het verwijderbesluit lang genoeg voor herstel. | Laat een oud object niet terugkeren via een vertraagde update. |
| Audio en sensoren | Laat oude audio vervallen. Voeg snelle meetwaarden samen waar dat kan. | Hervat de actuele stroom en markeer ontbrekende meetperioden. |

### Herstelprotocol voor eigen clients

1. Geef elke serverstart een identificatie en nummer wijzigingen in de volgorde waarin ze beschikbaar komen. Geef de beginstand een bijbehorend volgnummer. Gebruik voor blijvende meldingen daarnaast een stabiele ID over herstarts heen.
2. De client bewaart het laatst verwerkte herstelpunt. De server levert toegestane wijzigingen sinds dat punt. Een andere serverstart, gewijzigde zichtbaarheid of te oude buffer vraagt een nieuwe beginstand. Gebruik een expliciet herstelsignaal; overgeslagen nummers kunnen ook door filtering komen.
3. Bij een nieuwe beginstand vervangt de client de oude verzameling, inclusief verwijderde objecten. Verwerk updates die tijdens de overdracht binnenkwamen precies één keer in de weergave. Behoud compatibiliteit met bestaande CoT-clients.

### Wat ziet de marshal?

**Lokaal klaar → server heeft opgeslagen → marshal heeft bevestigd → afgehandeld.** Een verzendpoging is geen ontvangstbevestiging. Toon bij uitval de laatste bekende tijd, een duidelijke waarschuwing en de afgesproken alternatieve meldroute. Gebruik het systeem nooit als enige noodvoorziening.

**Acceptatieproef:** verbreek de verbinding 90 seconden, wijzig een positie, verwijder een marker en trek een melding in. Herstart daarna de server. De kaart bevat alleen de juiste actuele objecten; de melding blijft ingetrokken. Herhaal met een tragere client en met historie uitgeschakeld.

## 06 / Maak van koppelen een werkend veldproces

**Federatie heeft al transportcode.** `federatie.rs` bevat verbindingen, herstel en een tijdelijke wachtrij. De invoer in `evenement.rs::verbinden` verwerkt een code en schrijft een regel in het geheugen. `mag_doorsturen` heeft in deze bronstand alleen aanroepen in tests. Het formulier bewijst dus nog geen werkende verbinding met toegepaste evenementregels.

### Eén demonstratie die meerdere sprints verbindt

| Stap | Gewenst gedrag | Bewijs op beta |
|---|---|---|
| 1. Voorbereiden | De organisator maakt een speeldag met twee kanten, een offline kaart en een bewaartermijn. | Voorbeeldweergave per rol, met uitsluitend fictieve spelers. |
| 2. Koppelen | Een verbindingsbeheerder verwerkt toevoegen, wijzigen en stoppen zonder serverherstart. | Het scherm toont ‘opgeslagen’, ‘verbinden’, ‘actief’ of ‘onderbroken’, plus de laatste ontvangen update. |
| 3. Spelen | Posities en chat volgen de afspraken per team. Een marshal handelt een testmelding af. | Twee teamservers en een evenementserver tonen elk de afgesproken weergave. |
| 4. Herstellen | Een veldserver valt weg en komt terug. | Geen dubbele chat, verouderde marker of dubbele afhandeling. |
| 5. Afsluiten | ENDEX stopt delen en start de gekozen bewaartermijnen. | Een overzicht van aantallen, onderbrekingen en open acties, zonder standaard een spelerslijst te publiceren. |

### Privacy als productinstelling

Leg per gegeven vast wie het tijdens en na de speeldag mag zien. Maak publicatie van profiel, avatar en deelvoorbeeld één begrijpelijke keuze met een voorbeeld van de publieke kaart. Geef de kalender een minimale openbare weergave zonder interne notities. Gebruik dezelfde keuze voor de website, kaart, exports en koppelingen. Neem een ingetrokken keuze mee bij de volgende synchronisatie.

Laat de server aan de webapp melden welke handelingen voor de huidige rol beschikbaar zijn. Gebruik die informatie voor navigatie en uitleg. De server blijft elke handeling zelf beoordelen. Leg de zes rollen met verwachte uitkomsten vast in een gedeelde testtabel.

### Ontwerpkeuze bij uitval

Bewaar de gewenste koppeling apart van de actuele verbinding. Laat per koppeling één taak verantwoordelijk zijn voor opnieuw verbinden en stoppen. Bij ENDEX of ontkoppelen vervallen ook nog wachtende leveringen voor die speeldag. Demonstreer dit vóór gebruik met echte deelnemers.

Bronnen: `evenement.rs:45–99,180–197,224–236`, `federatie.rs:112–123,234,694–727`, `db.rs:843`, `web.rs`, `team.rs`.

## 07 / Van brede webapp naar snelle veldbediening

### Drie taken, drie startschermen

| Gebruiker | Eerste scherm | Wat uit beeld mag |
|---|---|---|
| Speler | Kaart, eigen status, bereik, team en een grote meldknop. | Technische configuratie, transportsystemen en query’s. |
| Marshal | Open meldingen op ouderdom, kaart, laatste update en eigenaar van de melding. | Serverupdates en ontwikkelopties. |
| Beheerder | Voorbereiding, verbindingen, opslag en laatste geslaagde herstelproef. | Voortdurende details over individuele posities. |

Behoud Basis/Pro en de bestaande egui-app. Splits `app.rs` per taak: begin bij de verwerking van `Notice`, daarna spelersbeheer en verbindingen. Haal de omzetting van berichten naar schermtoestand uit egui. Dan zijn dubbel ontvangen berichten, verwijderen, een lege toestand en herstel met gewone Rust-tests te controleren. Houd geselecteerde speler en kaartzoom vast bij herstel.

**Ontwerpproef:** laat vijf testers zonder uitleg koppelen, een oefenmelding herkennen en na een onderbreking bepalen of de kaart actueel is. Streef naar vier van vijf die binnen twee minuten zelfstandig op de kaart komen. Iedereen moet onderscheid kunnen maken tussen ‘wacht op verbinding’ en ‘bevestigd’. Gebruik tekst en vorm naast kleur.

### Android: bouw één echte keten

De bestaande mobiele proef toont een goede indeling met Kaart, Chat, Team en Meer. De drie tests betreffen lokale logica. In `experiments/mobile-poc/src/lib.rs` krijgen `time` en `stale` dezelfde waarde. `Hub::snapshot` houdt alleen nog geldige objecten over. Een vers aangemaakt punt kan dus alweer uit de kaart verdwijnen. `send_or_queue` retourneert bij bereik direct `true`; `drain_queue` leegt de rij zonder ontvangstbewijs.

1. **Gedeelde protocoltest.** Laat de server een synthetische QR produceren, de client de gecodeerde velden lezen en de server het CoT-bericht teruglezen. Test speciale tekens, coördinaten, verloop en klokverschil. Gebruik aparte typen voor toestelinschrijving en serverkoppeling.
2. **Eerste APK.** Kotlin/Compose met MapLibre en een kleine Rust-bibliotheek via UniFFI. Begin met een voorgrondkaart, twee fictieve spelers en herstel na vliegtuigstand. Toon de ouderdom van elke positie.
3. **Veldproef.** Test achtergrondlocatie met expliciete toestemming, zichtbare start/stop en scherm uit. Meet twee uur op twee Android-toestellen: batterijverlies, gaten in de route en tijd tot herstel. Vergelijk dezelfde route en instellingen. Voeg pas daarna BLE of spraak toe.

Bronnen: `skirmtak-ui/src/app.rs:239,755–790`, `hub.rs:348–357`, `web.rs:492–506`, `docs/nl/MOBIELE-APP.md`.

## 08 / Automatisering, hardware en releases

### Laat de interface precies vertellen wat werkt

Gebruik voor optionele functies vier losse feiten: **meegebouwd, ingesteld, actief, laatst geslaagd**. Een ingeschakelde feature zegt weinig over een gekoppeld toestel of een geslaagde verwerking. Toon diezelfde feiten op de statuspagina en in de API.

| Onderdeel | Aangetroffen | Aanbeveling |
|---|---|---|
| Rhai | `run_hook` heeft geen aanroepers. De helper leest een bestand en gebruikt gedeelde variabelen. De evaluator schrijft na succes een hele momentopname terug. | Test eerst één sensor die een scorebord bijwerkt. Gebruik een aparte uitvoertaak, vooraf geladen scripts, lokale invoer en alleen gewijzigde sleutels. Controleer conflicten en pas wijzigingen atomair toe. |
| Flows | Standaard meegebouwd. Volgens de overdracht zijn er vijf laadmeldingen in de editor. | Maak één werkende voorbeeldflow onderdeel van de rooktest. Behoud de werkende iframe-route tijdens de proef. |
| Zenoh en iroh | Er is opstartcode voor een sessie respectievelijk endpoint en gossip. | Houd experimenteel tot één bericht aantoonbaar tussen twee processen reist en na uitval herstelt. |
| CoreMP135 | Aparte LCD-client en server zonder standaardfeatures volgens de overdracht. | Gebruik als vaste proef voor geheugen, koude start en herstart. Toon op het LCD leeftijd van de laatste update en achterstand. |

### Twee distributies uit dezelfde bron

`cargo tree -e normal` voor de lokale host telt **411** unieke naam/versieparen standaard, **257** zonder standaardfeatures en **421** met Rhai naast standaard. Zonder Flows is dat circa 37% minder in de afhankelijkheidsgraaf. Dit voorspelt geen percentage voor bestandsgrootte, RAM of opstarttijd. Meet beide binaries op dezelfde machine.

`scripts/build.sh:10–42` slaat bij `--slim` de editorvoorbereiding over, maar test standaardfeatures. De checksumlijst neemt alle passende bestanden in `dist` mee. Een eerdere build kan zo in een nieuwe lijst belanden. Gebruik per uitvoering een lege uitvoermap, dezelfde features voor tests en build en een lijst met alleen de gemaakte bestanden.

### Voor iedere release

Gebruik een schone checkout en vaste toolversies. Test API, servervarianten, wasm en mobiele proef afzonderlijk. Bouw daarna de gevraagde doelplatformen, draai `scripts/rooktest.sh` op de nieuwe lokale binary en controleer de webapp in een browser. Noteer commit, features, grootte en checksums. Oefen herstel van programma én data op beta. Neem schemawijzigingen op in genummerde migraties met een test vanaf de vorige release.

Bronnen: `scripts.rs:32–96`, `ingest.rs:37–53`, `zenoh_bus.rs:38–51`, `iroh_net.rs:67–78`, `db.rs:154`, `scripts/build.sh`.

## 09 / Uitvoering en beslismomenten

**Werk aan maximaal twee trajecten tegelijk:** betrouwbaarheid van de server en één zichtbare veldproef. De volgorde hieronder is een voorstel voor werkpakketten. De omvang is relatief en bevat geen kalenderbelofte.

| Volgorde | Werkpakket | Omvang | Klaar wanneer |
|---|---|---|---|
| 1 · Sprint 21 | Releasecontrole en status van functies | Klein–middel | Een schone checkout slaagt, 144 vertaalmeldingen zijn afgehandeld, slim heeft eigen tests, publicatiekeuzes zijn gecontroleerd en beta kan terug. |
| 2 · Sprint 21 | Meetpunten en eerste nulmeting | Middel | Een herhaalbare proef levert vertraging, achterstand, opslagresultaat, CPU en RAM op. |
| 3 · Sprint 22 | Actuele kaart en blijvende meldingen | Groot | De herstelproef van hoofdstuk 5 slaagt met trage client, verbroken verbinding en herstart. |
| 4 · Sprint 23 | Dynamische teamkoppeling | Groot | Drie lokale instanties doorlopen de volledige speeldag uit hoofdstuk 6. |
| 5 · Parallel vanaf 22 | Gedeelde protocoltest en Android-kaart | Middel–groot | Twee toestellen zien na vliegtuigstand de juiste kaart. De praktijkmetingen zijn vastgelegd. |
| 6 · Daarna | Eén Rhai-regel en één Flows-voorbeeld | Middel | Beide verwerken dezelfde synthetische invoer. Een fout verandert de spelstand niet en is zichtbaar voor beheer. |

### Meetplan voor de eerste twee sprints

Test lokaal met 30, 150 en 300 gesimuleerde toestellen. Gebruik per profiel drie runs van tien minuten, met dezelfde hardware en kaart. Registreer per run groepsindeling, berichtgrootte, historie aan/uit en buildvariant. Voeg na de normale proef een trage ontvanger en een herverbinding toe.

- **Reactietijd:** meet van serverontvangst tot verwerking bij de testclient op dezelfde monotone klok. Voorstel bij 150 toestellen op lokaal netwerk: 95% binnen 500 ms. Rapporteer ook p99.
- **Herstel:** voorstel bij 150 toestellen: binnen vijf seconden na herverbinden dezelfde toegestane objecten als de referentie. Geen verdwenen bevestigde meldingen of dubbele afhandeling in de proef.
- **Opslag:** tel aangeboden, opgeslagen, samengevoegde, geweigerde en nog wachtende items per soort. Elk verschil moet verklaarbaar zijn. Meet ouderdom van het oudste item en wachttijd op de database.
- **Besluit:** optimaliseer routering alleen als de meting daar tijdverlies laat zien. Onderzoek een andere database pas als bundeling en gescheiden leeswerk onvoldoende blijken. Bij falend herstel blijft de proef op beta.

### Reproduceerbaarheid

`cargo test --locked -p skirmtak` met standaard, `--no-default-features` en `--features rhai`; `cargo test --locked -p skirmtak-api`; `cargo check --locked -p skirmtak-ui --target wasm32-unknown-unknown`; `cargo test --locked` in de mobiele proef. Tellingen via `git log -60 --name-only`, Rust-bestanden onder `crates/` en `cargo tree --locked -p skirmtak --prefix none -e normal`. De schone export bevatte `Cargo.toml`, `Cargo.lock` en `crates/`.

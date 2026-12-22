# SkirmTAK · Actieplan richting 0.2

## 01 / Van rapport naar speeldag

**22 december 2026 · uitgangspunt `7123cc4` · voorstel voor Sprints 21–24**

> De eindproef: twee teams koppelen aan één evenementserver. Een marshal handelt een oefenmelding af. Eén verbinding valt 90 seconden weg. Na herstel kloppen de kaart, de agenda en de meldingen. Ook de kleine veldserver blijft zelfstandig bruikbaar.

### Wat verandert ten opzichte van het architectuurrapport?

SurrealDB krijgt **nu** een eigen ontwikkeltraject naast de verbetering van de veldbediening. De eerste kandidaat is de centrale speeldagagenda, daarna de relaties tussen team, veld en evenement. De lokale SQLite-server blijft tijdens de proef de gezaghebbende bron. De keuze voor een centrale database volgt uit de vergelijking op pagina 3.

| Werkpakket | Verantwoordelijk | Op te leveren | Beslismoment |
|---|---|---|---|
| 21A · Release | Beheer en server | Lockfiles, vertalingen, builds per variant, terugzetproef | Alleen een geteste `0.1.14` naar beta. Productie vraagt een apart besluit. |
| 21B · Ontwerp en data | UI en opslag | Klikproef en agenda vergelijken met SurrealDB | Vier lokale dataproeven geslaagd; vijf gebruikerstests en de Rust-koppeling staan open. |
| 22 · Herstel | Server en webapp | Blijvende meldingen, kaart herstellen, agenda op de achtergrond vergelijken | Verder als de uitvalproef slaagt en verschillen verklaard zijn. |
| 23 · Speeldag | Federatie en veldtest | Drie servers, twee kanten, koppelen en stoppen zonder herstart | Geen achtergebleven delingen na ENDEX. Besluit over centrale agenda. |
| 24 · Mobiel | Android en protocol | Twee toestellen, één gedeelde protocoltest, kaart en vliegtuigstand | Meet accuverbruik, actualiteit en hersteltijd op hardware. |

### De eerste vijf wijzigingen, in volgorde

1. **Bouwcontrole:** leg de drie juiste workspaceversies vast, beslis expliciet over de mobiele lockfile en voeg de API-vertaaltest toe aan de bouwcontrole. Werk de 144 gemelde teksten weg.
2. **Distributie:** gebruik bij slim dezelfde features voor tests en binary, per build een lege uitvoermap en checksums van alleen die uitvoering. Test een schone checkout.
3. **Veldscherm:** voer de taken uit hoofdstuk 2 eerst met het klikmodel uit; bouw de gekozen indeling daarna in egui achter een instelbare optie.
4. **Agenda:** voeg een expliciet Rust-type voor de vijf velden toe, met een SQLite-lezer en een aparte vergelijkingsproef voor SurrealDB. Laat de bestaande API intact.
5. **Meetpunten:** registreer wachttijd, gegevensverlies, hersteltijd en synchronisatieachterstand. Gebruik aantallen per categorie zonder spelersnamen of coördinaten in de meetgegevens.

Bron: [architectuurrapport](ARCHITECTUURRAPPORT-2026-12.md). De rolverdeling beschrijft taken; er zijn geen personen ingepland.

## 02 / Eén blik op het veld

**[Open het klikbare schermontwerp](VELDPOST-CONCEPT.html)** in een browser. Kies een rol, simuleer uitval, herstel de verbinding en behandel een oefenmelding. Het bestand werkt offline met fictieve gegevens. De kaart is schematisch; knoppen veranderen alleen de lokale demonstratie.

### Wat ik op de bestaande schermen zie

| Observatie | Ontwerpbesluit | Waar in de webapp |
|---|---|---|
| Een eerder betascherm toont ‘8 online’, maar ook Blauw 5 en Rood 6. De code telt verbindingen en kaartobjecten apart. | Benoem beide grootheden. Toon de ouderdom van de stand. Controleer unieke spelers en meerdere apparaten vóór de naam ‘spelers’ definitief wordt. | `app/overzicht.rs:40–74` |
| Hetzelfde SOS staat bovenin, in een tegel en onder de snelknoppen. | Eén actiekaart met tijd, eigenaar en volgende handeling. Houd alleen buiten dit scherm een compacte melding in de bovenbalk. | `app/overzicht.rs`, `app.rs` |
| De linkerzijbalk en snelle acties herhalen veel bestemmingen. De nieuwere code voegt Query, Welkom en Builder toe. | Marshal: Overzicht, Kaart, Meldingen, Meer. Speler: Kaart, Chat, Team, Meer. Zet delen bij de speeldag, analyse bij beheer en bewerking bij Wallboard. | `app.rs`, `app/overzicht.rs:11–37` |
| Op de landelijke kaart concurreren lagen, meten, terugkijken en veldkeuze. | Open op het gekozen veld. Houd ‘Naar veld’, ‘Lagen’ en de geselecteerde marker zichtbaar. Zet meten en terugkijken onder Gereedschap. | `kaart.rs` |

### Vorm en gebruik

Behoud leisteen, amber en Phosphor. Gebruik amber voor de voornaamste actie, rood voor een open melding, tekst bij iedere status en een duidelijk focuskader. Teamkleur blijft in de marker met teamletter. Geef bij uitval het tijdstip van de laatste stand en de afgesproken alternatieve meldroute. Gebruik op mobiel vaste navigatie onderaan, minimaal 48 px voor acties en 56 px voor de belangrijkste veldknoppen. Test daglicht, 200% zoom en bediening zonder muis.

### Gebruikstest vóór de egui-ombouw

Vijf testers proberen om beurten het huidige scherm en het voorstel, in wisselende volgorde. Laat ze een melding vinden, het verschil tussen apparaten en posities uitleggen en bij uitval beslissen of een bevestiging gelukt is. Meet tijd, verkeerde keuzes en hulpvragen. Doel: vier van vijf vinden de melding in tien seconden; **alle vijf** herkennen een ontbrekende bevestiging. Pas zo nodig eerst het ontwerp aan.

Beoordeling op basis van bestaande lokale schermafbeeldingen en de UI-broncode, zonder actuele live sessie. De geteste breedtes van het HTML-concept zijn 320, 390, 768 en 1.366 px.

## 03 / SurrealDB: van proef naar besluit

**De huidige server opent SQLite** via `main.rs:221` en `db.rs`. `web.rs:1640` leest voor Live Queries de actuele stand uit `Hub`. De Query-Builder filtert lokaal en genereert SurrealQL als tekst. Het losse Rust-experiment gebruikt `kv-mem`. Geen van deze onderdelen maakt SurrealDB nu de primaire opslag.

### Eerste resultaat: lokale schijfopslag

De nieuwe proef `experiments/surrealdb-poc/agenda_proef.py` gebruikt het werkelijke SQLite-schema uit `team.rs` en de officiële CLI 3.3.0 met SurrealKV. Per stap leest een nieuw proces de gegevens terug. Vergeleken: ID, veld, titel, lokale starttekst en status. Inclusief een leeg veld, datum met en zonder tijd, aanhalingsteken en accent.

| Stap | SQLite / SurrealKV | Uitkomst |
|---|---|---|
| Drie fictieve speeldagen invoeren | 3 / 3 | Alle vijf velden gelijk |
| Dezelfde invoer herhalen | 3 / 3 | Geen extra records |
| Een speeldag afgelasten | 3 / 3 | Status gelijk |
| Een expliciete verwijdering verwerken | 2 / 2 | Dezelfde records over |

Dit bewijst een kleine gegevensoverdracht na normaal heropenen. Nog te onderzoeken: automatisch detecteren van wijzigingen, transacties met stemmen en rijders, gelijktijdige updates, crashherstel, grafen, Live Queries en snelheid. De proef draait buiten de hoofdbuild en leest geen bestaande spelersdatabase.

### Hoe we de overstap beheersbaar houden

1. **Afbakenen.** Definieer `AgendaItem` en `AgendaLezer` in Rust. Houd de SQL van de agenda achter deze grens. Gebruik een stabiele combinatie van bronserver, speeldag-ID en revisie; onderscheid een lokale datum van een tijdstip.
2. **Vergelijken.** Schrijf elke agendawijziging en een bijbehorende taak in dezelfde SQLite-transactie. Een aparte taak verwerkt wijzigingen op volgorde in SurrealDB. Herhalen is veilig; een oudere revisie kan geen verwijdering terugdraaien. Vergelijk ook periodiek een volledige kopie.
3. **Meerwaarde aantonen.** Test ‘welke teams spelen binnenkort op dit veld?’ met fictieve relaties in beide systemen. Meet bouwtijd, p95-leestijd, geheugen, herstart en herstel van een reservekopie op dezelfde machine. Houd accountgegevens, notities en GPS buiten deze proef.
4. **Beslissen.** Eis zeven dagen zonder onverklaarde afwijking, nul verdwenen bevestigde wijzigingen, geslaagde herstelproef en een aantoonbaar eenvoudiger of sneller teamoverzicht. Meet vooraf de beschikbare RAM-ruimte. Bij onvoldoende voordeel blijft SQLite leidend.

## 04 / Omschakelen, terugzetten en testen

### Wie mag schrijven?

| Fase | Enige bron voor de agenda | Terugweg |
|---|---|---|
| Proef | SQLite; SurrealDB ontvangt een afgeleide kopie. | Stop de vergelijker en bouw de kopie later opnieuw op. |
| Leesproef op beta | SQLite blijft schrijven; een instelbare optie leest uit de gecontroleerde kopie. | Bij een verschil of te oude kopie terug naar SQLite. |
| Mogelijke centrale ingebruikname | Pauzeer wijzigingen, werk achterstand weg, vergelijk alle records en maak een herstelpunt. Schakel daarna één schrijver om. | Pauzeer opnieuw, verwerk sinds het herstelpunt geaccepteerde wijzigingen terug, controleer aantallen én inhoud en open SQLite pas daarna voor schrijven. |

Een terugval naar een achtergebleven kopie na nieuwe schrijfacties kan wijzigingen verliezen. Oefen terugzetten met een afgelasting en een verwijdering na de omschakeling. Zolang die proef ontbreekt, blijft de overstap beperkt tot lezen. Ook na een positief besluit blijven lokale veldopslag en het SQLite-gebaseerde MBTiles-formaat bruikbaar. De TAK-routering en spraak krijgen geen verplichte externe database in hun verwerkingspad.

### Betrouwbaarheid en veldtest

- **Meldingen:** leg openen, bevestigen en afsluiten blijvend vast met ID en revisie, onafhankelijk van optionele positiehistorie. Toon pas ‘opgeslagen’ na een geslaagde transactie. Een tweede marshal ziet wie de melding al behandelt.
- **Kaart:** bewaar de recentste geldige positie per object. Vraag bij een gat in de stroom of een serverherstart een nieuwe toegestane stand op. Verwijder dan ook oude punten en behoud de gekozen uitsnede.
- **Veldserver:** onderscheid ‘regel opgeslagen’, ‘verbinden’, ‘actief’ en ‘onderbroken’. Laat één taak per koppeling herverbinden. Test met twee teams, een evenementserver, gewijzigde deelvoorkeuren en ENDEX.
- **Capaciteit:** drie runs van tien minuten met 30, 150 en 300 gesimuleerde toestellen per profiel. Voorstel bij 150 op lokaal netwerk: p95 onder 500 ms en kaart binnen vijf seconden na herverbinden actueel. Rapporteer ook p99, CPU, geheugen en wachtrijen.

### Licentie en distributie

De gecontroleerde [SurrealDB 3.3.0-licentie](https://github.com/surrealdb/surrealdb/blob/v3.3.0/LICENSE) vermeldt BSL 1.1 en een aanvullende gebruikstoestemming met een beperking voor databasehosting waarbij derden schema’s of tabellen kunnen beheren. Controleer de exacte gekozen versie en distributievorm vóór uitrol. Houd het experiment en de database apart van de MIT/Apache-hoofdbuild. Gebruik voor gebruikers vaste toepassingsfuncties. Een aparte dienst neemt licentievoorwaarden niet weg.

## 05 / Reticulum als latere proef

**Advies: reserveer een proef voor korte berichten bij onderbroken bereik.** Reticulum verzorgt de netwerklaag. LXMF biedt daarop berichten, afleverinformatie en optionele tussenstations die berichten bewaren tot een ontvanger weer bereikbaar is. Dat past bij een korte mededeling van de organisatie of een vertraagde statusupdate van een veldpost.

| Gebruik | Eerste keuze | Reden |
|---|---|---|
| Live kaart en teamkoppeling | Bestaande IP-verbinding en federatie | Snelle updates, bestaande clients en herstel via een nieuwe kaartstand. |
| Bestaande LoRa-apparaten | Meshtastic behouden | Beschikbare integratie. Gedeeld gebruik van LoRa maakt twee protocollen nog niet onderling compatibel. |
| Kort bericht bij tijdelijk ontbrekend bereik | Reticulum met LXMF onderzoeken | Mogelijkheid tot uitgestelde bezorging. Meet de extra waarde ten opzichte van de bestaande wachtrij. |
| Spraak, video, kaartpakketten en continue GPS | Buiten de smalbandproef houden | Ander bandbreedte- en vertragingsprofiel. |

### Voorwaarden en proefopzet

1. Controleer vóór integratie de gebruiksvoorwaarden van beide projecten voor de beoogde sporttoepassing. De huidige licenties bevatten onder meer beperkingen rond systemen met functies voor opzettelijke schade aan mensen en gebruik voor AI-trainingsdatasets. Bij twijfel eerst schriftelijke verduidelijking vragen. Controleer ook frequentie, zendvermogen en zendtijd vóór een radioproef.
2. Voer na akkoord een losse proef uit met de officiële software via een besloten lokaal IP-netwerk. Gebruik uitsluitend fictieve organisatorische tekstberichten. Houd de koppeling optioneel en buiten de serverbinary. Er is geen radio nodig voor de eerste vergelijking.
3. Verstuur 30 genummerde oefenberichten. Maak de ontvanger tijdelijk onbereikbaar. Controleer bezorging via een tussenstation, duplicaten, berichtverval en tijd tot herstel. Herhaal met de bestaande federatiewachtrij. Een technisch ontvangstbewijs is iets anders dan bevestiging door een persoon.
4. Ga alleen verder als de proef onder dezelfde uitvalcondities aantoonbaar iets toevoegt. Gebruik nooit een experimentele verbinding als enige route voor noodmeldingen.

### Na de veldproef

Pak Rhai en Flows op met één gedeelde sensorproef. Werk daarna de Android-kaart uit met Compose en UniFFI. Houd iOS, BLE en geïntegreerde spraak buiten de eerste APK. Herzie de volgorde als gebruikerstests aantonen dat een andere taak meer tijd kost tijdens een speeldag.

Bronnen: [Reticulum-licentie](https://github.com/markqvist/Reticulum/blob/master/LICENSE), [LXMF-licentie](https://github.com/markqvist/LXMF/blob/master/LICENSE), [LXMF en Propagation Nodes](https://github.com/markqvist/LXMF#propagation-nodes). De licentiebeoordeling is een aandachtspunt voor besluitvorming, geen juridisch advies.

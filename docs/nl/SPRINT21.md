# Sprint 21 — veldpost en opslag

22 december 2026 · [Voortgang](https://actiepunten.pewpatrol.nl/#voortgang) · [Beta](https://beta.pewpatrol.nl)

## Op beta

- De mobiele navigatie biedt drie directe bestemmingen en Meer. Beheerders en
  kijkers krijgen Veld, Kaart en Chat; de bestaande spelersweergave krijgt
  Kaart, Team en Spraak. Spelerschat blijft een aparte ontwikkeltaak.
- Het smalle overzicht laat eerst meldingen zien. **Bekijk kaart** verlaat
  terugkijken en volgen en centreert de kaart op de melding. Tijdens herstel
  worden afstanden naar spelers niet getoond.
- De webapp gebruikt `/api/live?snapshot=1`. De server stuurt eerst de bestaande
  `Notice`-berichten, daarna `{"kind":"snapshot_ready"}` en elke tien seconden
  `{"kind":"heartbeat"}`. Andere afnemers van `/api/live` houden hun formaat.
  De app vervangt de kaart, verbindingslijst en recente chat na de eindmarkering.
  Live sporen en ongelezen-teller beginnen daarbij opnieuw. Na 35 seconden zonder
  bericht of na sluiten probeert de app opnieuw te verbinden. Een gemiste reeks
  in de serverbuffer leidt voor deze clients tot een nieuwe verbinding.
- Browserproef met de demokijker op 390 × 844: normale stand, sluiting van
  alleen deze testsocket, waarschuwing en tweede volledige beginstand. Er is
  nog geen garantie op volledig herstel na een serverherstart. De in-memory
  gegevens zijn tijdelijk. Er zijn geen blijvende SOS-bevestigingen op beta.
- Optionele historie: `skirmtak_history_queued` meet het aantal wachtende
  berichten. `skirmtak_history_total{stage="offered|written|failed|dropped"}`
  geeft vier afzonderlijke tellers. Een mislukte batch draait terug. Een
  mislukte of geweigerde batch wordt geteld en gelogd, niet opnieuw aangeboden.

## Lokale controles

| Proef | Resultaat |
|---|---|
| Server standaard en zonder standaardfeatures | ieder 76 geslaagd |
| `--features rhai` | 79 geslaagd, inclusief drie automatische hooks en rollback |
| Gedeelde API | 3 geslaagd, inclusief de vertalingen |
| Mobiele proef | 7 geslaagd, inclusief 4 tests uit de serverparser |
| Eerste x86_64-bouwvergelijking | 47.460.400 bytes standaard, 21.452.560 bytes slim, beide checksums en rooktests geslaagd |
| Agenda met SurrealDB 3.3.0 | synthetische wijzigingen, opnieuw aanbieden, verwijderen, export en import in een nieuwe map geslaagd |

De rooktest controleert nu de Engelse logregel én het specifieke serienummer.
De gedocumenteerde hooks staan in [RHAI.md](RHAI.md). Die zijn lokaal met
een versnelde testklok en een synthetische CoT-melding gecontroleerd.
De [Rust-agendaproef](../../experiments/surrealdb-poc/README.md) gebruikt
de officiële CLI. SQLite is leidend. De wachtrij van dit voorbeeld staat
uitsluitend in een tijdelijke database. Er loopt geen synchronisatie op beta.

## Nulmeting van de interne routering

```sh
cargo test --locked -p skirmtak --no-default-features hub_nulmeting -- --ignored --nocapture
```

Eén lokale run met debugbuild, één groep, een opwarmronde en tien meetrondes.
Gemeten: duur van `Hub::publish`, inclusief toestelupdate in SQLite in geheugen.
De test leest elke ontvanger na ieder bericht uit en controleert de inhoud.
De ontvangstcontrole, netwerk, rendering en historie vallen buiten de tijdmeting.

| Clients | Berichten | Gecontroleerde afleveringen | p95 | p99 |
|---:|---:|---:|---:|---:|
| 30 | 300 | 8.700 | 75,7 µs | 85,0 µs |
| 150 | 1.500 | 223.500 | 93,4 µs | 106,6 µs |
| 300 | 3.000 | 897.000 | 133,5 µs | 154,4 µs |

## Nog te bewijzen

1. De [vijf gebruikerstests](TESTGIDS-BETA.md), in het bijzonder met zonlicht en op kleinere schermen.
2. De langdurige end-to-endmeting inclusief netwerk, history, trage ontvanger en browser.
3. Zeven dagen agendavergelijking, stemmen en rijders, gecontroleerde overgang en terugweg.
4. Blijvende meldingsstatus en deduplicatie over herstarts; daarna de uitvalproef
   van 90 seconden met twee teams, een evenementserver en ENDEX.
5. Een echte Android-build en metingen op twee telefoons. De mobiele proef simuleert transport.
6. Flows-voorbeeld en editor, plus de gebruiksvoorwaarden van Reticulum/LXMF vóór enige integratie.

# Commandostructuur en rechten: root-, veld- en teamservers

> Stand: **concept / idee** (22-12-2026). Voor later uitbouwen. Bouwt voort op [Evenementmodus](EVENEMENT.md) en
> [NABV als rootserver](NABV.md).

![Schema: drielaags commandostructuur en rechtenmatrix voor rootserver, veldserver en teamservers](../img/roadmap/nabv-command.svg)

## 1. De drie lagen

| Laag | Rollen | Ziet | Mag doen | Mag **niet** |
|---|---|---|---|---|
| **Rootserver** *(bijv. NABV)* | `bond_beheer` | Register van velden, events, lidmaatschapstatus, goedgekeurde eindstanden, geaggregeerde EHBO-cijfers | Velden registreren/intrekken, OIDC-lidmaatschap & inschrijf-tokens uitgeven, uitslagen publiceren | **Geen** live GPS-posities, **geen** teamchat, **geen** `ENDEX` overrulen |
| **Veldserver** *(organisatie / evenement)* | `veld_eigenaar`, `spelleider` (HQ), `marshal`, `ehbo` | Alle spelers van alle teams op dit veld, alle SOS/medic-meldingen, scorebord, klok & fases | `START` / `CEASE FIRE` / `ENDEX` naar alle teams, kanten (`Rood`/`Blauw`) indelen, doel-claims bevestigen, gastaccounts/QR uitgeven, speler schorsen van *dit* event | **Geen** interne teamchat/plannen inzien, **geen** accounts op teamservers wijzigen |
| **Teamserver** *(team, bijv. PewPatrol)* | `team_beheer`, `team_lead` (CO), `squad_lead` (SL), `medic`, `speler`, `kijker` | Eigen team (+ eigen **kant** als beide kanten delen), eigen markers, interne chat, spraak, PMR/LoRa | Eigen accounts & certificaten beheren, bepalen *wat* met de veldserver/kant gedeeld wordt (minimaal: SOS + ENDEX), squad-opdrachten & markers sturen | **Geen** posities/chat van de andere kant zien, **geen** `ENDEX` of scorebord van de veldserver aanpassen |

## 2. Rechten per spelrol

- **`spelleider` (HQ):** bedient klok, fases, omroep, doelen en kanten; ziet volledige replay achteraf.
- **`marshal`:** ziet iedereen + dichtstbijzijnde SOS eerst, eigen Mumble-kanaal, mag speler tijdelijk "OUT" / "pauze" markeren of een claim bevestigen.
- **`ehbo`:** ziet actieve SOS/medic-meldingen + exacte positie & route (ook op eigen DECT-handset/telefoon), *geen* spelerschat of tactische markers.
- **`team_lead` (CO):** praat op het **kant-kanaal** (met andere teams van dezelfde kant), stuurt doel-claims naar HQ, mag teammarkers delen met de hele kant.
- **`squad_lead` (SL):** ziet eigen squad extra duidelijk, zet aanwijzer/markers voor de eigen squad.
- **`medic` (in-game):** krijgt in-game "hit/medic"-meldingen binnen van de eigen kant.
- **`speler`:** ziet eigen team (en evt. eigen kant), eigen chat, en ontvangt `CEASE FIRE` / `ENDEX`.
- **`kijker`:** alleen-lezen, eventueel met vertraging (of alleen tellingen `<5` per sector op een publieke kaart).

## 3. Regels die de server afdwingt

1. **Veiligheid gaat altijd boven:** `CEASE FIRE`, `real world` en `SOS / medic` mogen *nooit* door een teamfilter of kantregel worden geblokkeerd.
2. **Eerlijkheid door ontwerp:** elke boodschap krijgt `bron_server`, `team` en `kant`. De veldserver blokkeert kruisverkeer tussen kanten; interne teamchat verlaat de teamserver nooit.
3. **Minste rechten (AVG):** een rol ziet alleen wat nodig is (bijv. EHBO ziet alleen noodgevallen, de bond ziet helemaal geen live GPS).
4. **Overrule-knop met auditlog:** een `team_beheer` kan de koppeling met de veldserver direct verbreken, en elk belangrijk commando (`ENDEX`, kick, claim-bevestiging, kantenwissel) komt in een kort **auditlog**.

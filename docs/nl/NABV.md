# NABV als rootserver: velden, teams en officiële koppelingen

> Stand: **concept / idee** (22-12-2026). Bouwt voort op [Evenementmodus](EVENEMENT.md).

![Schema: drielaags commandostructuur en rechtenmatrix voor rootserver, veldserver en teamservers](../img/roadmap/nabv-command.svg)

## Het idee

Een getrapte federatie over heel Nederland (en later daarbuiten):

```
                NABV rootserver (optioneel, landelijk)
       ┌──────────────┬────────────────────┬───────────────┐
       ▼              ▼                    ▼               ▼
  Veldserver A   Veldserver B         Veldserver C    (landelijke API:
  (organisatie)  (Balls & Arrows)     (organisatie)    lidmaatschap, events,
   ┌───┴───┐       ┌───┴───┐                          uitslagen, veiligheid)
Team 1  Team 2   PewPatrol  Team Red
```

1. **NABV-laag (rootserver):**
   - Register van aangesloten velden/organisaties (naam, locatie, veldkit, geplande evenementen).
   - **Officiële koppeling voor leden & inschrijven** (via OIDC / API, *nooit* door wachtwoorden op te slaan bij een
     veld of team): speler meldt zich met één klik aan voor een speeldag bij een veld en krijgt direct een geldig
     tijdelijk certificaat of gastaccount voor dat evenement.
   - **Veiligheid & incidenten (geaggregeerd):** optioneel geanonimiseerde incidentstatistieken (bijv. aantal
     EHBO-meldingen per type veld) — *zonder* live locaties van spelers naar de bond te sturen.
   - **Landelijke competities / ranglijsten:** goedgekeurde eindstanden en resultaten van evenementservers.
2. **Veldlaag (organisatie / evenementserver):**
   - Haalt de geautoriseerde deelnemerslijst en veldkit op, runt klok/fases/scorebord/marshals.
   - Koppelt teamservers met één verbinding (`wss://`), met afgedwongen regels per koppeling en kanten (rood/blauw).
3. **Teamlaag (teamserver):**
   - Eigen accounts, eigen chat, plannen, Mumble, PMR en LoRa. Deelt alleen wat de regels en het team toestaan.

## Waarom dit sterk is (en wat er voor nodig is)

**Sterke kanten voor een bond/organisatie:**
- **Één keer inloggen & minder gedoe bij de poort:** speler is lid → inschrijving bij een veld klopt meteen →
  QR of enrollment werkt direct zonder losse spreadsheets.
- **Veiligheid overal op dezelfde manier:** elke organisatie en elk team spreekt hetzelfde protocol voor SOS,
  medic en ENDEX.
- **Geen verplichte cloud of vendor lock-in:** SkirmTAK is MIT/Apache-2.0. De bond kan het zelf draaien of een
  eigen implementatie bouwen op dezelfde open API.

**Eerlijke randvoorwaarden (belangrijk om vooraf te benoemen):**
- **Privacy (AVG/GDPR):** een bond moet *niet* standaard live GPS-tracks van alle leden ontvangen. Minimale
  gegevens: "lid X mag vandaag meedoen op veld Y" (korte token / OIDC-claim, liefst met pseudoniem/callsign).
- **Koppelcontract (API/OIDC):** in de praktijk heeft een bond eerst behoefte aan een duidelijk, gedocumenteerd
  OIDC-/REST-contract (zoals: lidmaatschapscheck, evenementlijst, inschrijving bevestigen, certificaat/gasttoken
  uitgeven). De live kaart blijft lokaal bij het veld en het team.
- **Stappenplan:**
  1. Eerst bewijzen op één veld (zie [EVENEMENT.md](EVENEMENT.md): Balls & Arrows, proef op een gewone speeldag).
  2. Daarna een open **evenement- & inschrijf-API** + **OIDC-login** in SkirmTAK bouwen.
  3. Met een werkende demo + cijfers uit de praktijk het gesprek met de NABV aangaan.

## Inspiratie uit airsoftmap.nl: wat een landelijk portaal echt nuttig maakt

[airsoftmap.nl](https://airsoftmap.nl/) (onafhankelijk, niet gelieerd aan NABV/ACA) laat goed zien wat spelers en teams
écht willen zien naast de tactische kaart:

1. **Alle velden met filters:** NL (26 locaties) en BE (11 locaties), filterbaar op *Outdoor*, *CQB / Indoor*,
   *Schietbaan*, *België* en *Huurset beschikbaar* (handig voor intro's en nieuwkomers).
2. **"Dit weekend"-agenda met weerbericht:** open skirms op zaterdag en zondag, met direct daarnaast de
   weersverwachting per locatie (via [Open-Meteo](https://open-meteo.com/): temperatuur, regenkans en mm neerslag).
3. **Grote events & toernooien:** milsims, tacsims en toernooien (zoals NABV CQB-toernooien) met datum, facties,
   korte uitleg, directe aanmeldlink en *"Op de kaart"*.
4. **Praktische veldinfo & regels:** voorzieningen, route, FPS/joule- en veldregels, plus een *"Starten met airsoft"*-gids.
5. **Koppelen met SkirmTAK (optionele ideeën voor de rootserver):**
   - **Eén klik "Spelen met ons team":** prik een open skirm uit de landelijke agenda in het *Team*-tabblad, inclusief
     carpool, iCal-feed en het bijbehorende veld-datapakket (luchtfoto + spawns).
   - **Weerswaarschuwing in *Overzicht*:** Open-Meteo API naast de gekozen speeldag (geen API-sleutel nodig).
   - **Samenwerken i.p.v. scrapen:** bij gebruik van gegevens van derden altijd een open JSON/iCal-feed of
     samenwerking met de maker en de velden afspreken.

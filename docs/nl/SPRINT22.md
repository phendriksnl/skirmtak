# Sprint 22 — SOS-taken voor de spelleiding

Een **signaal** komt van een toestel of de commandopost. Een **taak** houdt bij
wie de melding behandelt. De kaart toont het signaal zolang het geldig is.
De taak kan ook na het verlopen van de locatie of een serverherstart openstaan.
Controleer de actuele locatie via de portofoon. Gebruik voor echte noodsituaties
altijd de afgesproken noodprocedure van de locatie.

## Wat ziet de marshal?

1. Bij een open taak verschijnt bovenaan **SOS-taken** met nummer, roepnaam,
   type en tijdstip van de eerste melding.
2. Kies **SOS bevestigen**. Wacht tot de server de naam van de behandelaar toont.
   Als twee marshals tegelijk reageren, geldt de eerste opgeslagen bevestiging.
3. Kies **Taak afronden** zodra de hulpvraag is afgehandeld. Alleen de
   behandelaar of een beheerder kan dit doen. Het toestel kan nog steeds uitzenden.
4. Bij een verbindingsfout zijn de knoppen uitgeschakeld. Na herstel haalt
   de app de stand opnieuw op. Controleer de naam voordat je verdergaat.

Een marshal ziet taken voor de eigen TAK-groepen en algemene meldingen.
Beheerders zien alle groepen. Spelers, teamleiders en kijkers hebben geen
toegang tot deze takenlijst. Dit verandert de bestaande kaartrechten niet.
Test een melding uitsluitend op een geïsoleerde oefenserver: een echte
uitzending kan ook op gekoppelde toestellen terechtkomen.

## Technische afspraken

- `GET /api/sos` geeft de open taken. De webapp vraagt deze iedere vijf seconden op.
  `POST /api/sos/{id}/bevestig` en `POST /api/sos/{id}/afronden` schrijven de
  wijziging in één SQLite-transactie. Bij een conflict volgt HTTP 409.
- Alleen CoT-noodmeldingen zonder specifieke bestemming worden opgenomen.
  De sleutel bestaat uit de toestel-UID en de gesorteerde groepen. Zolang de
  taak open is, verlengt een nieuwer bericht van hetzelfde type binnen de
  geldigheidsduur de bestaande melding. Oudere berichten worden genegeerd.
  Bij gelijke tijd gaat annulering voor. Een annulering sluit de laatste taak
  van die bron. Een nieuwer signaal na afronding maakt een nieuwe taak aan.
- De aparte tabel bevat onder meer UID, groepen, roepnaam, meldingstype,
  tijdstippen en gebruikersnamen van behandelaars. De tabel bevat geen
  coördinaten of vrije berichttekst. De bestaande CoT-historie staat hier los van.
- Lokale controles: heropenen van SQLite, herhaling, annulering, twee
  behandelaars, rol- en groepsgrenzen. De rooktest draait een tijdelijke
  server en controleert de bevestiging na een procesherstart.

## Nog open voor productie

De taken zijn lokaal per server. De proef met twee teams, een evenementserver
en 90 seconden uitval moet nog plaatsvinden. Ook de bewaartermijn, gedrag bij
afwijkende toestelklokken en zichtbare waarschuwingen bij een mislukte eerste
opslag vragen nog aandacht. Een opslagfout verschijnt nu in het serverlog.

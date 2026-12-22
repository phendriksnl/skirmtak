# Evenementmodus: het veld draait één server, elk team koppelt zijn eigen server

> Stand: **concept**. De basis (federatie: één verbinding tussen twee SkirmTAK-servers) bestaat al, zie
> [FEDERATIE.md](../FEDERATIE.md). Overzicht: <https://roadmap.pewpatrol.nl/#evenement>.

![Schema: evenementserver bij de organisatie met spelleiding, scorebord en marshals; daaronder teamservers die met één verbinding aanhaken](../img/roadmap/event-federation.svg)

## Het idee

De organisatie van een veld of evenement (bijvoorbeeld Balls and Arrows) draait zelf een SkirmTAK-server: de
**evenementserver**. Teams die al een eigen SkirmTAK hebben, laten hun **teamserver** daar met één verbinding op
aanhaken. Teams zonder eigen server en losse spelers verbinden hun telefoon direct met de evenementserver.

- **De spelleiding** ziet alle spelers van alle teams op één kaart, krijgt noodmeldingen en "medic" meteen binnen,
  en bedient klok, fases en ENDEX voor het hele veld.
- **Marshals** hebben ATAK of iTAK op de evenementserver: ze zien iedereen, de dichtstbijzijnde SOS eerst, en hebben
  een eigen Mumble-kanaal.
- **Het scorebord** houdt doelen, veroveringen en punten per team bij, op een tv bij de commandopost en live in de
  apps van de teams.
- **Elk team houdt zijn eigen server**: eigen accounts, eigen chat, plannen en markers, eigen spraak, PMR en LoRa.
  Wat het team deelt, staat in vaste regels die de evenementserver afdwingt.

## Wat gaat waarheen

| Wat | Van → naar | Wie ziet het |
|---|---|---|
| Posities van spelers | team → evenement | spelleiding en marshals; teams van **dezelfde kant** als dat is afgesproken (zie hieronder); **nooit** de andere kant |
| Noodmelding, medic, "speler gewond" | team → evenement | meteen bij de marshals, met plek |
| Claim op een doel ("B is van ons") | team → evenement | spelleiding bevestigt, dan het scorebord |
| Chat naar de spelleiding | team → evenement | spelleiding |
| Klok, fase, start, ENDEX, cease fire | evenement → alle teams | alle telefoons van alle teams (als noodmelding) |
| Veldkit: grens, spawns, doelen, no-go-zones | evenement → alle teams | iedereen |
| Stand en veroverde doelen | evenement → alle teams | iedereen |
| Posities van marshals (optioneel) | evenement → alle teams | iedereen, zodat je een marshal kunt vinden |
| Chat, markers en plannen binnen een team | blijft op de teamserver | alleen het team |

### Kanten: rood en blauw over teams heen

Meestal spelen grote kanten tegen elkaar, bijvoorbeeld rood tegen blauw, en elke kant bestaat uit meerdere teams.
Als de spelleiding en de teams dat willen, kan de evenementserver teams aan een **kant** koppelen. Teams van dezelfde
kant zien dan elkaars spelers op de kaart, als eigen kleur maar met hun teamnaam erbij (`viper@pewpatrol`), en
kunnen een gezamenlijk kanaal voor chat en spraak krijgen. Zo werkt een kant als één groot team, terwijl elk team zijn
eigen server, accounts en interne chat houdt.

- De spelleiding deelt de teams in per spel (in de app of via de veldkit) en kan dat per ronde wisselen.
- Elk team zet in zijn eigen regels aan of het met zijn kant deelt. Zonder toestemming van beide gaat er niets over.
- Wat naar de eigen kant gaat: posities, markers die een team als "voor de kant" deelt, kant-chat. Plannen en interne
  chat blijven op de teamserver.
- Naar de andere kant gaat nooit iets, ook niet via een omweg: de evenementserver controleert elk bericht op kant.

Een team kan minder delen (minimaal: noodmeldingen en ENDEX ontvangen). De organisatie kan regels voorschrijven,
bijvoorbeeld "posities delen is verplicht voor veiligheid". Na het evenement krijgt de spelleiding het volledige
terugkijken, en elk team alleen zijn eigen deel plus de doelen en de stand.

## Waarom dit vet is

- **Veiligheid**: marshals zien waar een gewonde speler is, ook van een team dat ze niet kennen.
- **Eerlijk**: plannen van het ene team komen nooit bij het andere. Dat dwingt de server af, niet afspraken.
- **Minder gedoe bij de poort**: teams met een eigen server hoeven niets opnieuw te koppelen. Hun telefoons blijven
  op hun eigen server. Alleen losse spelers scannen een QR voor een gastaccount.
- **Scorebord en show**: tv met stand en klok, sirene bij een verovering (Flows), publieke kaart voor toeschouwers
  met aantallen per sector in plaats van namen.
- **Werkt zonder internet**: de evenementserver kan op het veld staan (mini-pc of veldnode), met een eigen wifi;
  teamservers koppelen via 4G/5G of via die wifi.

## Wat er al is en wat er nog moet

| Onderdeel | Stand |
|---|---|
| Federatie: één WebSocket per koppeling, buffer bij slechte verbinding, spraak, video, geen lussen | klaar |
| Meerdere servers aan één centrale server | klaar (zonder regels: alles wordt gedeeld) |
| Teamserver houdt eigen accounts en CA (`accounts = false`) | klaar |
| **Regels per koppeling**: wat mag erheen, voor wie zichtbaar (posities alleen voor spelleiding/marshals) | te bouwen, 2-3 dagen |
| **Team-naamruimte**: `viper@pewpatrol`, geen botsende callsigns of uid's | te bouwen, 1 dag |
| **Kanten** (rood/blauw over teams heen): indeling per spel, positie- en kant-chat delen binnen de kant | te bouwen, 1-2 dagen (bovenop de regels per koppeling) |
| **Marshal-rol** met eigen groep, Mumble-kanaal en "dichtstbijzijnde SOS" | te bouwen, 1 dag |
| **Scorebord**: doelen met eigenaar en tijd, punten, claims bevestigen, regels via Flows | te bouwen, 3-4 dagen |
| Klok, fases en ENDEX naar alle teams | deels (ENDEX/omroep bestaat; klok en fases nieuw), 1 dag |
| Wallboard en publieke kaart | gepland in de nieuwe webapp |
| Gastaccounts met QR bij de poort | gepland |
| Koppeltoken per team als QR, uitnodigen vanuit de evenementserver | te bouwen, ½ dag |

Grof: twee tot drie weken werk voor een eerste versie die op een echt evenement getest kan worden.

## Voorstel aan de organisatie

1. Eerst een proef op een gewone speeldag: de organisatie draait de evenementserver (wij helpen), PewPatrol koppelt
   zijn teamserver, en een of twee marshals gebruiken ATAK.
2. Alleen veiligheid en ENDEX delen; nog geen scorebord.
3. Daarna het scorebord en de tv, en andere teams uitnodigen.

Open vragen: wie beheert de evenementserver op de dag zelf? Wat moet er verplicht gedeeld worden? Hoe lang
bewaren we gegevens (voorstel: alles weg na 30 dagen, behalve de stand)? En wat vinden spelers ervan dat de
spelleiding hun positie ziet?

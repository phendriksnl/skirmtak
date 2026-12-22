# Telefonie op het veld: SIP naast TAK en Mumble

> Stand: **idee**. Overzicht: <https://roadmap.pewpatrol.nl/#telefonie>. Engels: [TELEPHONY.md](../TELEPHONY.md).

![Schema: SkirmTAK met een SIP-module naast TAK, Mumble en Flows; daaromheen DECT-handsets voor marshals, telefoons van spelers, luidsprekers en veldtelefoons als doel](../img/roadmap/telephony.svg)

SkirmTAK heeft al een eigen Mumble-server, noodmeldingen, omroep en (binnenkort) Flows en een scorebord. Met een
telefooncentrale erbij worden gewone telefoons, DECT-handsets, oude veldtelefoons en luidsprekers onderdeel van het
spel en van de veiligheid.

## Ideeën

| # | Idee | Wat het oplevert | Moeite |
|---|---|---|---|
| T1 | **Inbellen op een teamkanaal** (SIP ⇄ Mumble): elk Mumble-kanaal krijgt een toestelnummer | Luisteren en praten met een DECT-handset, een SIP-app of een gewone telefoon. Push-to-talk met een toets (`*`) | 3-5 d |
| T2 | **SOS als belronde** | Noodmelding in ATAK → SkirmTAK belt de dichtstbijzijnde marshal, dan de volgende, dan de EHBO. Gesproken bericht met sector en callsign; toets 1 = "ik ga". Wie gaat, staat in ATAK en op de tv | 2-3 d |
| T3 | **Marshals met DECT-handsets** | Een SIP-DECT-basisstation bij de commandopost. Handsets zijn robuust, gaan dagen mee op een accu en hebben geen smartphone nodig. DECT is vergunningvrij | 1 d (inrichten) |
| T4 | **Omroep met luidsprekers** (SIP-paging) | Hoorns bij spawns en parkeerplaats: ENDEX, "nog 5 minuten", sirene bij een verovering. Vanuit de app, het scorebord of Flows | 1-2 d |
| T5 | **Veldtelefoon als doel** | Een oude (bakelieten) telefoon met een ATA in een bunker. Opnemen, code intoetsen → het doel is van jouw kant (scorebord). Of: "bel HQ voor intel" geeft een ingesproken briefing of een coördinaat | 1-2 d (bovenop het scorebord) |
| T6 | **Spraak naar tekst** | Een ingesproken bericht ("vijand bij de brug, vier man") wordt offline omgezet (Whisper) en komt als GeoChat-bericht binnen | 2 d |
| T7 | **Commandopost op één nummer** | De organisatie of het thuisfront belt één gewoon nummer (SIP-trunk) en komt bij de commandopost uit, met een keuzemenu | 1 d |
| T8 | **Eén account, één QR** | Dezelfde QR die ATAK koppelt, zet ook een SIP-app (bijv. Linphone) klaar. Zelfde gebruikersnaam en wachtwoord, later via LDAP | 1 d |
| T9 | **PMR meeluisteren via de telefoon** | Wat SkirmTAK al van PMR446 ontvangt, is als luisterkanaal te bellen. Alleen luisteren: zenden vraagt een typegoedgekeurde portofoon | ½ d |

## Bouwen: twee stappen

1. **Proef met een losse centrale.** rustpbx (MIT, Rust) of Asterisk naast SkirmTAK, met een SIP-trunk ertussen.
   SkirmTAK krijgt een kleine SIP-client die een Mumble-kanaal of een omroep doorverbindt. Snel te testen, met de
   telefoons en het DECT-station die we al kunnen lenen.
2. **In de binary.** Een eigen, kleine SIP-module op basis van `rsipstack` (MIT, dezelfde bibliotheek als rustpbx):
   registrar, toestel per callsign en per kanaal, Opus ⇄ G.711, DTMF. Spraak met Piper (tekst → spraak) en Whisper
   (spraak → tekst), allebei offline. Dan blijft het één statische binary, ook op de veldnode.

## Eerlijk

- SkirmTAK belt **nooit zelf 112**. Hulpdiensten bellen blijft een beslissing van een mens; de app kan wel vastleggen
  "112 gebeld om 14:02".
- Een SIP-trunk naar gewone nummers kost een paar euro per maand, plus belkosten.
- Gesprekken opnemen alleen als iedereen dat vooraf weet. Voorstel: standaard niet opnemen, behalve ingesproken
  berichten (T6).
- Op het veld moet er bereik zijn: DECT reikt buiten zo'n 300 m per basisstation, meerdere basisstations kunnen.
  Waar dat niet genoeg is, blijven 4G, PMR en LoRa.

## Vragen

- Wie heeft er nog telefoons, een DECT-basisstation, een ATA of een oude veldtelefoon liggen?
- Wil de organisatie (evenementmodus) de SOS-belronde en de luidsprekers?
- Welke kanalen moeten inbelbaar zijn, en met welke pincode?

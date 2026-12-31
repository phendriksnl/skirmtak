*[English](en/VOICE.md) · Nederlands*

# Spraak (ingebouwde Mumble-server)

SkirmTAK heeft een eigen Mumble-server. Spelers praten via internet (4G/wifi) met hun team, en de commandopost
hoort de PMR446-portofoons live mee. Er is geen aparte Murmur-installatie nodig en er zijn geen aparte accounts:
je logt in met je SkirmTAK-callsign en -wachtwoord.

## Verbinden

| Toestel | App | Hoe |
|---|---|---|
| Android | **Mumla** (F-Droid, Play Store) | Koppelpagina of webapp → 🎧 *Openen in Mumla/Mumble*, of met de hand |
| iPhone/iPad | **Mumble** (App Store) | Idem |
| Pc | Mumble 1.4/1.5 | Met de hand |

- **Met de hand:** server `tak.example.org`, poort `64738`, gebruikersnaam = je callsign, wachtwoord = je SkirmTAK-wachtwoord.
  Een koppelcode werkt ook, maar die verloopt; gebruik dus je eigen wachtwoord.
- **De link** is `mumble://<callsign>@tak.example.org:64738/?title=SkirmTAK&version=1.2.0`. Je vindt hem in de
  webapp (🎧 Spraak) en op de koppelpagina.
- **Certificaat:** de server gebruikt het SkirmTAK-certificaat. Mumla en Mumble vragen één keer of je de server
  vertrouwt; kies *Accepteren*. Staat er een publiek certificaat in `ca.public_cert`/`public_key`, dan wordt dat
  gebruikt en komt die vraag niet.
- **Instellingen:** zet **push-to-talk** aan (Mumla: Instellingen → Audio → Push to talk). Op het veld kun je een
  bluetooth-PTT-knop of de volumeknop gebruiken.

Spraak (Opus) gaat over **UDP** als dat werkt (minder vertraging, geen haperende TCP-verbinding op slechte 4G),
versleuteld met OCB2-AES128 zoals bij elke Mumble-server. Komt UDP er niet door (firewall, strenge NAT, een
port-forward voor alleen TCP), dan merkt de app dat zelf en gaat spraak via de bestaande TCP/TLS-verbinding
(getunneld). UDP is dus optioneel maar beter: **zet poort 64738 open voor TCP én UDP**. Wil je toch alles over
TCP, zet dan in Mumla onder **Instellingen → Algemeen → Netwerk** de optie **Alleen TCP** aan en verbind opnieuw.
Test in **Algemeen** om de beurt met PTT. Controleer of Android microfoontoegang toestaat en of
Mumla tijdens het indrukken aangeeft dat je spreekt. Een geslaagde aanmelding of kanaalwissel
bevestigt alleen de besturingsverbinding.

## Kanalen

```
SkirmTAK
├── Algemeen            iedereen
├── Commandopost        alleen beheerders en groep *
├── Team Blauw          alleen groep Blauw (en *)
├── Team Rood           alleen groep Rood (en *)
└── PMR446              spraak per kanaal instelbaar
    ├── PMR 1  (446,00625 MHz)
    ├── …
    └── PMR 16 (446,19375 MHz)
```

Dit zijn de namen met `language = "nl"`; standaard (`"en"`) heten de ingebouwde kanalen General, Command post enz.
Teamkanalen heten naar de groepen, en zelf ingestelde namen in `kanalen` blijven zoals ze zijn.

- **Teamkanalen** worden gemaakt uit de groepen van de spelers. Een nieuwe groep krijgt vanzelf een kanaal zodra
  iemand van die groep verbindt. Wie niet in de groep zit, kan het kanaal niet in.
- **PMR-kanalen** bestaan alleen als de PMR-ontvanger aan staat. In elk kanaal zit een bot ("📻 PMR 3") die
  uitzendt wat de SDR op dat kanaal ontvangt. De bot zet het om naar Opus, standaard 16 kbit/s.
- **Spraak → PMR446 → PMR 3**: met het recht `mumble_admin` schakel je voor dat kanaal live tussen
  **Alleen luisteren** en **Spraak aan**. De bot blijft hoorbaar. Bij een gekoppelde zender gaat spraak
  ook naar de portofoon. Alleen luisteren blokkeert nieuwe spraakpakketten naar die zender.
  **Na een herstart** staat het geconfigureerde zendkanaal weer aan. Andere lokale PMR-kanalen volgen
  `mumble.pmr_spreken` (standaard uit). Gebruik de schakelaar dus niet als permanente zendblokkering.
- **Meeluisteren** (Mumble 1.4+/Mumla): blijf in je teamkanaal en volg daarnaast een PMR-kanaal. Je hoort dan
  allebei. Dat doe je met lang drukken op het kanaal → *Listen*.
- **Kijkers** (zoals `demo` in de demo) kunnen in Algemeen en de PMR-kanalen luisteren, maar niet praten.
- **Tekstberichten** naar een kanaal of persoon werken. Kanalen aanmaken of hernoemen in de app kan niet; dat
  regelt de server.

## Instellingen

Webapp → ⚙ Instellingen → **🎧 Spraak (Mumble)**, of in `skirmtak.toml`:

```toml
[mumble]
enabled = true
listen = "0.0.0.0:64738"   # TCP en UDP op dezelfde poort
udp = true                 # spraak over UDP als het kan; false = alleen de TCP-tunnel (zoals vroeger)
welcome = "Welkom bij SkirmTAK."
kanalen = ["Algemeen"]       # vaste kanalen voor iedereen
commandopost = true
groep_kanalen = true
pmr_kanalen = true
pmr_bitrate = 16000
```

Een wijziging werkt na een herstart van de server.

In de webapp laat het tabblad **🎧 Spraak** de kanalen zien, met wie er in zit en wie er praat (🔊). Het tabblad
wordt elke 2 seconden bijgewerkt. Iedereen die is ingelogd ziet dit tabblad, ook gewone spelers.

## Techniek

- **Protocol:** Mumble 1.4: control via TLS en protobuf; spraak in het legacy-pakketformaat, óf over UDP
  (versleuteld, `CryptSetup` met per sessie een willekeurige sleutel en nonces, OCB2-AES128 inclusief Mumbles
  XEX*-tegenmaatregel) óf als `UDPTunnel` over TLS. De server meldt zich als 1.4, dus ook Mumble 1.5-clients
  gebruiken het legacy-formaat (het protobuf-UDP-formaat van 1.5 is niet nodig). De onversleutelde UDP-ping
  voor de serverlijst in de app (gebruikers, bandbreedte) krijgt ook antwoord.
- **UDP of tunnel:** een client wordt herkend aan zijn UDP-bronadres (een onbekend adres koppelen we door het
  pakket te ontsleutelen met de sleutels van sessies zonder UDP-adres, zoals murmur). Spraak naar een speler gaat
  via UDP zolang die recent een geldig UDP-pakket stuurde; stuurt hij spraak door de tunnel (of het *Alleen
  TCP*-signaal van Mumla), dan gaat het weer door de tunnel. Met `udp = false` stuurt de server geen
  `CryptSetup` en blijft alles op TCP. Lukt het openen van de UDP-poort niet, dan logt de server een
  waarschuwing en draait hij alleen met TCP.
- **Opus:** de server stuurt spraak van spelers ongewijzigd door, zonder te decoderen. Alleen de PMR-audio wordt
  gecodeerd: 8 kHz mono, 20 ms per pakket. Daarvoor gebruikt de server `unsafe-libopus`, libopus omgezet naar
  Rust, zodat er geen C-toolchain nodig is voor musl/aarch64.
- **Getest:**
  - `cargo test`: inloggen, kanaalrechten, doorsturen en PMR-audio (Opus) tot en met het decoderen bij de client.
  - `cargo test`: OCB2-AES128 tegen Mumbles eigen testsuite (de vectoren uit draft-krovetz-ocb-00, alle lengtes,
    XEX*-aanval, verloren/late/herhaalde pakketten, geknoei), en versleutelde UDP-spraak tussen twee clients met
    terugval op de tunnel, nonce-resync en het weigeren van herhaalde pakketten.
  - Met de echte clientbibliotheek pymumble: verbinden, de kanaalboom, PMR-audio ontvangen, twee spelers die
    elkaar horen in Team Blauw, en inloggen met een hoofdletter.
- **Nog niet:** fluisteren naar doelen (VoiceTarget), opnemen, en een spraakknop in de webapp.

## Poorten

| | Echte server | Demo |
|---|---|---|
| Mumble | `tak.example.org:64738` | `skirmtak-demo.barfu.nl:18738` |

Zet 64738 open voor **TCP én UDP**. De publieke host van de demo stuurt de poort alleen als ruwe TCP door naar
de container; daar valt spraak dus terug op de tunnel.

## Nederlandse transcriptie met TinyASR (experimenteel)

Kies **TinyASR · NL** bij een opname of **TinyASR · WAV** voor een lokaal bestand
van maximaal 32 MB. Klik op **Transcribeer in het Nederlands**. Gebruik HTTPS of
localhost. De browser haalt bij de eerste herkenning circa 40 MB gecontroleerde
modelbestanden en software van GitHub. GitHub ziet dit downloadverzoek. De audio
blijft na het ophalen in de browser. Kopieer de tekst voor je het tabblad sluit.

Voor het radiologboek moeten PMR-opnames aanstaan. Kies **TinyASR · Live** en
**Start live transcriptie**. Laat het tabblad open. De browser controleert tussen
herkenningen elke 1,5 seconde of er nieuwe afgeronde opnames zijn. Zoek in de laatste
50 regels en luister terug om namen en getallen te controleren. Het lokale log verdwijnt
bij sluiten. De server bewaart de originele opnames volgens de PMR-instellingen.

Delen via [berichtstromen](API.md) staat standaard uit. Als een beheerder dit
aanzet, kunnen kijkers, beheerders en gekoppelde systemen nieuwe transcripties
ontvangen en bewaren. Stoppen trekt eerder gedeelde tekst niet terug. Verwerk en
deel uitsluitend verkeer waarvoor je toestemming hebt.

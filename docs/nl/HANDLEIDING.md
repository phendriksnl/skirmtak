[English](../GUIDE.md) · **Nederlands**

# Handleiding SkirmTAK: van download tot speldag

Deze handleiding brengt je van een lege server naar een spel waarin iedereen op de kaart staat. We gaan ervan uit dat je
weet wat ATAK is, niet dat je systeembeheerder bent. De details staan in de andere docs; dit is de route erdoorheen.

**Inhoud:** [1. Wat je nodig hebt](#1-wat-je-nodig-hebt) · [2. Installeren](#2-installeren) · [3. HTTPS voor de webapp](#3-https-voor-de-webapp) ·
[4. Installatiewizard](#4-installatiewizard) · [5. Teams en groepen](#5-teams-en-groepen) · [6. Telefoons](#6-telefoons) ·
[7. Voor het spel](#7-voor-het-spel) · [8. De speldag](#8-de-speldag) · [9. Achteraf](#9-achteraf) ·
[10. Updates en back-ups](#10-updates-en-back-ups) · [11. Problemen oplossen](#11-problemen-oplossen)

## 1. Wat je nodig hebt

- **Een machine die telefoons kunnen bereiken.** Meestal een kleine VPS met een publiek IP-adres (1 vCPU en 1 GB RAM is
  ruim genoeg voor een team). Een laptop of Raspberry Pi 4/5 op het veld kan ook. Telefoons gaan dan op de wifi-hotspot
  ervan, of bereiken hem via een VPN.
- **Een domeinnaam** (of subdomein), bijv. `tak.jouwteam.nl`, die naar die machine wijst. Een IP-adres werkt ook, maar
  inschrijven met QR en HTTPS gaan makkelijker met een naam.
- **Open poorten** (TCP): `8089` CoT over TLS, `8443` Marti-API, `8446` inschrijven, en `443` (of `8080`) voor de webapp.
  Optioneel: `64738` Mumble (TCP+UDP).
- **Telefoons** met ATAK-CIV (Android, Google Play) of iTAK (iOS, App Store). WinTAK zou ook moeten werken.

## 2. Installeren

Download de binary voor jouw machine uit de [nieuwste release](https://github.com/phendriksnl/skirmtak/releases/latest):
`skirmtak-x86_64` (de meeste servers en pc's) of `skirmtak-aarch64` (Raspberry Pi 4/5, ARM-servers). Het zijn statische
Linux-binaries; je hoeft verder niets te installeren.

```sh
curl -LO https://github.com/phendriksnl/skirmtak/releases/latest/download/skirmtak-x86_64
sudo install -m 755 skirmtak-x86_64 /usr/local/bin/skirmtak

# een gebruiker en een thuismap voor de gegevens
sudo useradd -r -m -d /var/lib/skirmtak skirmtak
sudo -u skirmtak skirmtak --config /var/lib/skirmtak/skirmtak.toml init --hostname tak.jouwteam.nl
```

Laat het draaien als dienst met de unit in [`deploy/skirmtak.service`](../../deploy/skirmtak.service):

```sh
sudo curl -o /etc/systemd/system/skirmtak.service https://raw.githubusercontent.com/phendriksnl/skirmtak/main/deploy/skirmtak.service
sudo systemctl daemon-reload && sudo systemctl enable --now skirmtak
journalctl -u skirmtak -f      # in het log staat de installatiecode die je bij stap 4 nodig hebt
```

Alles wat SkirmTAK opslaat staat in `/var/lib/skirmtak/`: de instellingen (`skirmtak.toml`) en `data/` met de
SQLite-database, de certificaatautoriteit (`data/ca/`) en geüploade bestanden.

Teksten die de server zelf naar telefoons en Mumble stuurt (chatmeldingen, kanaalnamen, namen van data packages) zijn
standaard Engels; zet `language = "nl"` in `skirmtak.toml` (of ⚙ Instellingen → 🌐 Server) voor Nederlands.

> **Firewall:** zet 8089, 8443 en 8446 open naar internet. Houd de webpoort (8080) dicht en zet er HTTPS voor (volgende stap),
> of zet hem alleen open op je eigen netwerk.

## 3. HTTPS voor de webapp

De TAK-poorten gebruiken de eigen certificaten van SkirmTAK; daar hoef je niets voor te doen. De webapp op poort 8080
praat gewoon HTTP. Zet er dus een reverse proxy met een echt certificaat voor. Met [Caddy](https://caddyserver.com) zijn
dat drie regels:

```
tak.jouwteam.nl {
	reverse_proxy 127.0.0.1:8080
}
```

Caddy haalt zelf een Let's Encrypt-certificaat op. nginx of Traefik werken op dezelfde manier. WebSockets moeten wel
door kunnen: de live kaart gebruikt `/api/live`.

**Tip:** geef SkirmTAK hetzelfde Let's Encrypt-certificaat voor de inschrijfpoort. Dan werkt inschrijven met QR zonder
certificaatwaarschuwing op de telefoon. Zet daarvoor `ca.public_cert` en `ca.public_key` in `skirmtak.toml` op de
`fullchain.pem` en de privésleutel. Zie [Telefoons](TELEFOONS.md#inschrijven-via-qr-en-het-certificaat-op-8446).

## 4. Installatiewizard

Open `https://tak.jouwteam.nl`. Zolang er nog geen beheerder is, start de webapp de **installatiewizard**. Die vraagt
eerst om de installatiecode uit het log (staat ook in `data/installatiecode`). Daarna:

1. **Server**: de naam waarmee telefoons de server bereiken (die komt in het servercertificaat), plus extra namen/IP's.
2. **Beheerder**: je eigen account.
3. **Opties**: TCP zonder TLS (alleen voor je eigen netwerk), openbaar meekijken, spraak, enzovoort.
4. **Spelers**: plak een lijst met callsigns en hun team, bijv. `viper Blauw`, `hawk Rood`. SkirmTAK maakt de accounts aan
   en toont per speler een QR-code.

Na een herstart heeft het servercertificaat de goede naam. Alles kun je later aanpassen onder **⚙ Instellingen**.

De webapp volgt de taal van je browser (Nederlands of Engels); met de 🌐-knop rechtsboven wissel je. Onder
**⚙ Instellingen → 🗺 Web en velden** zet je de naam die de app toont (*naam in de webapp*), bijv. de naam van je team.

## 5. Teams en groepen

**Groepen** bepalen wie wie ziet. Spelers in groep `Blauw` zien elkaars posities, markers en chat; spelers in `Rood`
zien die van hen. Groep `*` is de **commandopost**: die ziet alles (spelleiding, organisatie). Een speler kan in meer
dan één groep zitten. Geen groep betekent de openbare groep `__ANON__`.

Los van groepen staan de **ATAK-teamkleur en -rol** (het gekleurde stipje en het rolicoon in ATAK). Die zet je per speler
onder **👥 Spelers** (kolommen *ATAK-team* en *ATAK-rol*), of één keer voor *iedereen*. SkirmTAK stuurt ze als
**apparaatprofiel** naar ATAK, elke keer dat de telefoon verbinding maakt. Met de knop 📲 gaat het meteen.

Accountrollen: **admin** (alles), **user** (speler: eigen account en telefoon), **kijker** (ziet alles in de webapp,
wijzigt niets; voor toeschouwers en demo's).

## 6. Telefoons

De snelste manier, per speler: **👥 Spelers → 📱 koppelen**. Of de speler doet het zelf onder
**👤 Mijn account → 📱 Telefoon koppelen**.

- **ATAK:** Settings → Network Preferences → Quick Connect → scan de QR-code. ATAK schrijft zich zelf in.
- **iTAK:** Settings → Network → Servers → + → Scan QR; vul de koppelcode in als wachtwoord.
- **Geen QR bij de hand?** Het tabblad 🔗 geeft een link naar een koppelpagina. Stuur die via WhatsApp of e-mail. De speler
  opent hem op de telefoon en tikt op het pakket voor ATAK of iTAK.

Een koppelcode werkt 24 uur, drie keer, en geeft nooit het echte wachtwoord prijs. Details en wat iOS anders doet:
[Telefoons](TELEFOONS.md).

Telefoon kwijt of gestolen? **📡 Verbindingen → 🚫 blokkeren** (op apparaat-id: de verbinding gaat dicht en inschrijven
wordt geweigerd). Trek daarna het certificaat van de speler in onder **🔐 Certificaten**.

## 7. Voor het spel

- **Veldkit:** kies onder **🗺 Kaartpakketten** het veld en druk op *📲 naar alle telefoons*. Telefoons krijgen een offline
  luchtfoto, de veldgrens, spawns en doelen als ATAK-data package. Zo werkt de kaart zonder mobiele data.
  Je eigen veld: zie [Kaarten](KAARTEN.md).
- **Welkomstbericht:** **⚙ Instellingen → 👋 Welkomstbericht en 🛰 GPS van de server**, één regel per groep
  (`Blauw = Verzamelen bij spawn NW`). Elke telefoon krijgt het als privéchat bij het verbinden (hoogstens één keer per 12 uur).
- **Spraak (optioneel):** spelers installeren Mumla (Android) of Mumble (iOS/pc) en loggen in met hun SkirmTAK-account op
  poort 64738. Er zijn kanalen per team plus een commandokanaal. Zie [Spraak](SPRAAK.md).
- **LoRa (optioneel):** een Meshtastic-node aan de server (USB of wifi) zet spelers zonder bereik op de kaart. Zie
  [Meshtastic](MESHTASTIC.md).
- **Portofoons (optioneel):** een RTL-SDR-stick luistert alle PMR446-kanalen af. De commandopost luistert live mee en de
  opnames worden bewaard. Zie [Spraak](SPRAAK.md).
- **Test:** twee telefoons in verschillende groepen. Die mogen elkaar niet zien; de commandopost ziet ze allebei.

## 8. De speldag

De **🗺 Kaart** is het beeld van de commandopost; in **📣 Commandopost** zit de chat.

| Je wilt | Doe dit |
|---|---|
| Iedereen / één team / één speler iets zeggen | 📣 Commandopost → kies de ontvanger, typ, Enter |
| Een doel of vijand op alle kaarten zetten | rechtsklik op de kaart → soort marker, naam → *Plaatsen* |
| Een plek aanwijzen voor iedereen ("ga daarheen") | rechtsklik → **👉 Aanwijzen** (staat 5 minuten op elke telefoon) |
| Zien hoe ver en in welke richting | **📏 meten**, klik A en B aan |
| Een speler in beeld houden | klik op de speler → **🎯 volgen op de kaart** |
| Het spel starten/stoppen of iedereen waarschuwen | 📣 Commandopost → Omroep / alarm (bijv. *Ring The Bell*) |
| Een marker van alle telefoons halen | klik erop → *🗑 Bij iedereen verwijderen* |

Ongelezen chat zie je als 💬 op het tabblad Commandopost. Noodmeldingen van spelers (de 911-knop van ATAK) verschijnen als
een kloppende ring.

## 9. Achteraf

- **⏪ terugkijken** (op de kaart): kies de dag, druk op ▶ en kies een snelheid. Je ziet elke speler en marker zoals ze
  toen waren, met de chat van dat moment. Ideaal voor de nabespreking.
- **⬇ GPX** in het terugkijkpaneel: de sporen van iedereen voor Google Earth, QGIS of Strava.
- De geschiedenis blijft standaard 30 dagen bewaard (`cot.history_days`).

## 10. Updates en back-ups

**Bijwerken:** download de nieuwe binary, vervang `/usr/local/bin/skirmtak` en voer `systemctl restart skirmtak` uit.
Telefoons maken vanzelf opnieuw verbinding.

**Back-up:** stop de dienst en kopieer `/var/lib/skirmtak/` (of gebruik `sqlite3 data/skirmtak.db ".backup …"` terwijl
hij draait). Bewaar `data/ca/` goed: daarmee blijven alle bestaande telefooncertificaten geldig op een nieuwe server.

## 11. Problemen oplossen

| Wat je ziet | Waarschijnlijke oorzaak |
|---|---|
| Telefoon krijgt helemaal geen verbinding | poort 8089 staat niet open, of de servernaam in het certificaat klopt niet (kijk bij ⚙ Instellingen → 🌐 Server en herstart na een wijziging) |
| Inschrijven met QR geeft een certificaatfout | geen publiek certificaat op 8446: gebruik het pakket van de koppelpagina, of zet `ca.public_cert` |
| iTAK weigert het pakket | open het **iTAK**-pakket, niet dat voor ATAK; zie [Telefoons](TELEFOONS.md) |
| Spelers zien het andere team | controleer de groepen onder 👥 Spelers; `*` ziet alles |
| Telefoon maakt verbinding en valt na een tijdje weg | mobiel netwerk of batterijbesparing; ATAK pingt elke ~15 s, SkirmTAK verbreekt stille verbindingen na 2 minuten |
| Een nieuwe ATAK-versie blijft niet verbonden | zet *TAK Protocol v1 (protobuf)* uit onder ⚙ Instellingen → 📨 CoT en meld het in Issues |
| De webapp toont "offline" | de reverse proxy laat geen WebSockets door (`/api/live`) |

Kom je er niet uit? Open een [issue](https://github.com/phendriksnl/skirmtak/issues) met het log (`journalctl -u skirmtak`)
en je ATAK/iTAK-versie.

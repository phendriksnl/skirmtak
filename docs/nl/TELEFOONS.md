*[English](en/PHONES.md) · Nederlands*

# Telefoons koppelen (ATAK, iTAK, WinTAK)

## Snelst: koppellink of QR

Webapp → **👤 Mijn account → 📱 Telefoon koppelen**. Een beheerder kan dit ook doen voor een speler, via **Spelers → 📱 koppelen**.

Je krijgt een **koppelcode** (bijv. `a2jk-k587-vxfc`):
- Geldig voor **24 uur** en **3 keer** te gebruiken. Via de API is dat instelbaar: `POST /api/koppel {"username","uren","keer"}`.
- De code werkt als wachtwoord bij het inschrijven. Het echte wachtwoord komt dus nooit in een QR-code of chatbericht.

Het venster heeft drie tabbladen:

| Tabblad | Wat |
|---|---|
| 🤖 ATAK | QR `tak://com.atakmap.app/enroll?host=…&username=…&token=<code>`: scannen in ATAK (Network Preferences → Quick Connect). Of de knop **ATAK-pakket**. |
| 🍏 iTAK | QR `SkirmTAK,<server>,8089,SSL`: scannen in iTAK (Settings → Network → Servers → + → Scan QR). Daarna vraagt iTAK om gebruikersnaam en wachtwoord: vul dan de koppelcode in. Of de knop **iTAK-pakket**. |
| 🔗 Doorsturen | De link `https://<server>/koppel/<code>`: als QR om met de camera te scannen, of te kopiëren, of te versturen via WhatsApp of mail. |

De **koppelpagina** (`/koppel/<code>`) werkt zonder inloggen en is gemaakt voor de telefoon. Er staan op:
- een downloadknop voor het ATAK-pakket en een voor het iTAK-pakket;
- een knop "Openen in ATAK";
- de QR-codes;
- de gegevens om met de hand in te vullen.

Elke download en elke inschrijving telt als één keer gebruik. Is de code op of verlopen, dan zegt de pagina dat.

## Pakketten

| | ATAK / WinTAK | iTAK |
|---|---|---|
| Bestand | `skirmtak-<naam>.zip` | `skirmtak-<naam>-itak.zip` |
| Inhoud | `MANIFEST/manifest.xml` + `certs/config.pref`, `truststore.p12`, `<naam>.p12` | `config.pref`, `truststore.p12`, `<naam>.p12` in de root, zonder MANIFEST |
| Openen | "Openen met ATAK", of Import Manager → Local SD | Bestanden → delen → iTAK, of Servers → + → Upload Server Package |

Het wachtwoord van de `.p12`-bestanden is `ca.p12_password` (standaard `atakatak`).

Elk pakket bevat een **nieuw clientcertificaat**. Dat staat onder Certificaten en kun je daar intrekken.

## Wat iTAK (iOS) anders doet, en hoe skirmtak daarmee omgaat

| iOS/iTAK | skirmtak |
|---|---|
| iOS weigert servercertificaten die langer dan **825 dagen** geldig zijn (gemeten van `notBefore` tot `notAfter`). Ook de SAN met de hostnaam en EKU *serverAuth* zijn verplicht. | Het servercertificaat is 800 dagen geldig en heeft SAN en EKU. Een oud certificaat dat te lang geldig is, wordt bij het starten automatisch vervangen. |
| iOS importeert alleen `.p12`-bestanden in het klassieke formaat (SHA1-MAC, 3DES/RC2), geen AES. | De pakketten gebruiken dat formaat. |
| iTAK wil bij inschrijven (`/Marti/api/tls/signClient/v2`) **JSON** (`signedCert`, `ca0`, `ca1`), soms met `Accept: text/plain`. ATAK wil XML. | Het formaat hangt af van de `Accept`-header, net als bij OTS. |
| iTAK zet vaak een **hoofdletter** voor de gebruikersnaam (autocorrectie). | Bij inschrijven doen hoofdletters er niet toe. |
| iTAK verwacht een configpakket **zonder MANIFEST**, met de bestanden in de root. | Er is een apart iTAK-pakket. |
| iTAK stuurt `CreatorUid` (met hoofdletter) bij het uploaden van data packages. | Beide schrijfwijzen werken. |
| Pakketlijst (`/Marti/sync/search`): iTAK volgt TAK Server (getallen als tekst, `Keywords` als lijst). ATAK leest `PrimaryKey` met `getInt` en verwerpt bij één fout de hele lijst. | Het antwoord is zoals bij TAK Server/OTS: werkt voor beide. Een test bewaakt dat. |
| iTAK zet `<?xml …?>` voor CoT-berichten en gebruikt soms enkele aanhalingstekens. | De stream slaat de XML-kop over; de XML-parser accepteert beide soorten aanhalingstekens. |

## Inschrijven via QR en het certificaat op 8446

Bij inschrijven via QR (ATAK Quick Connect, iTAK Scan QR) maakt de telefoon eerst verbinding met poort **8446**. Op dat moment kent de telefoon de SkirmTAK-CA nog niet.
- **Met een publiek certificaat** op 8446 (`ca.public_cert`, bijv. de `fullchain.pem` van Let's Encrypt) gaat dat vanzelf goed.
- **Zonder publiek certificaat** vraagt iTAK of je de server vertrouwt. ATAK kan een certificaatfout geven.
- **De pakketten werken altijd**: daar zit de truststore al in.

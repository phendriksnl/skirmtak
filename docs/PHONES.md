*English · [Nederlands](../TELEFOONS.md)*

# Pairing phones (ATAK, iTAK, WinTAK)

## Fastest: pairing link or QR

Web app → **👤 My account → 📱 Pair phone**. An administrator can also do this for a player, via **Players → 📱 pair**.

You get a **pairing code** (e.g. `a2jk-k587-vxfc`):
- Valid for **24 hours** and usable **3 times**. Via the API this is configurable: `POST /api/koppel {"username","uren","keer"}` (`uren` = hours, `keer` = number of uses).
- The code acts as the password during enrollment. So the real password never ends up in a QR code or chat message.

The dialog has three tabs:

| Tab | What |
|---|---|
| 🤖 ATAK | QR `tak://com.atakmap.app/enroll?host=…&username=…&token=<code>`: scan it in ATAK (Network Preferences → Quick Connect). Or the **ATAK package** button. |
| 🍏 iTAK | QR `SkirmTAK,<server>,8089,SSL`: scan it in iTAK (Settings → Network → Servers → + → Scan QR). iTAK then asks for a username and password: enter the pairing code as the password. Or the **iTAK package** button. |
| 🔗 Forward | The link `https://<server>/koppel/<code>`: as a QR to scan with the camera, or to copy, or to send via WhatsApp or email. |

The **pairing page** (`/koppel/<code>`) works without logging in and is designed for the phone. It contains:
- a download button for the ATAK package and one for the iTAK package;
- an "Open in ATAK" button;
- the QR codes;
- the details for entering by hand.

Every download and every enrollment counts as one use. If the code is used up or expired, the page says so.

## Packages

| | ATAK / WinTAK | iTAK |
|---|---|---|
| File | `skirmtak-<naam>.zip` | `skirmtak-<naam>-itak.zip` |
| Contents | `MANIFEST/manifest.xml` + `certs/config.pref`, `truststore.p12`, `<naam>.p12` | `config.pref`, `truststore.p12`, `<naam>.p12` in the root, without MANIFEST |
| Opening | "Open with ATAK", or Import Manager → Local SD | Files → share → iTAK, or Servers → + → Upload Server Package |

(`<naam>` = the user name.) The password of the `.p12` files is `ca.p12_password` (default `atakatak`).

Each package contains a **new client certificate**. It is listed under Certificates and can be revoked there.

## What iTAK (iOS) does differently, and how skirmtak deals with it

| iOS/iTAK | skirmtak |
|---|---|
| iOS rejects server certificates valid for longer than **825 days** (measured from `notBefore` to `notAfter`). The SAN with the hostname and the EKU *serverAuth* are also mandatory. | The server certificate is valid for 800 days and has SAN and EKU. An old certificate that is valid for too long is replaced automatically at startup. |
| iOS only imports `.p12` files in the classic format (SHA1 MAC, 3DES/RC2), not AES. | The packages use that format. |
| On enrollment (`/Marti/api/tls/signClient/v2`) iTAK wants **JSON** (`signedCert`, `ca0`, `ca1`), sometimes with `Accept: text/plain`. ATAK wants XML. | The format depends on the `Accept` header, just like in OTS. |
| iTAK often capitalises the **first letter** of the username (autocorrect). | Capitalisation doesn't matter on enrollment. |
| iTAK expects a config package **without MANIFEST**, with the files in the root. | There is a separate iTAK package. |
| iTAK sends `CreatorUid` (capitalised) when uploading data packages. | Both spellings work. |
| Package list (`/Marti/sync/search`): iTAK follows TAK Server (numbers as strings, `Keywords` as a list). ATAK reads `PrimaryKey` with `getInt` and rejects the entire list on a single error. | The response matches TAK Server/OTS: works for both. A test guards this. |
| iTAK puts `<?xml …?>` in front of CoT messages and sometimes uses single quotes. | The stream skips the XML declaration; the XML parser accepts both kinds of quotes. |

## Enrolling via QR and the certificate on 8446

When enrolling via QR (ATAK Quick Connect, iTAK Scan QR) the phone first connects to port **8446**. At that moment the phone does not yet know the SkirmTAK CA.
- **With a public certificate** on 8446 (`ca.public_cert`, e.g. the Let's Encrypt `fullchain.pem`) this just works.
- **Without a public certificate** iTAK asks whether you trust the server. ATAK may show a certificate error.
- **The packages always work**: they already contain the truststore.

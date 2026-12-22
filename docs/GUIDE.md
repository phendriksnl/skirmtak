**English** · [Nederlands](nl/HANDLEIDING.md)

# SkirmTAK guide: from download to game day

This guide takes you from an empty server to a game where everyone is on the map. It assumes you know what ATAK is,
not that you're a sysadmin. Details live in the other docs; this is the path through them.

**Contents:** [1. What you need](#1-what-you-need) · [2. Install](#2-install) · [3. HTTPS for the web app](#3-https-for-the-web-app) ·
[4. Setup wizard](#4-setup-wizard) · [5. Teams and groups](#5-teams-and-groups) · [6. Phones](#6-phones) ·
[7. Before the game](#7-before-the-game) · [8. Game day](#8-game-day) · [9. Afterwards](#9-afterwards) ·
[10. Updates and backups](#10-updates-and-backups) · [11. Troubleshooting](#11-troubleshooting)

## 1. What you need

- **A machine that phones can reach.** Usually a small VPS (1 vCPU, 1 GB RAM is plenty for a team) with a public IP.
  A laptop or Raspberry Pi 4/5 at the field works too: then phones join its Wi-Fi hotspot or reach it over a VPN.
- **A domain name** (or subdomain), e.g. `tak.yourteam.org`, pointing to that machine. An IP address works, but QR
  enrollment and HTTPS are easier with a name.
- **Open ports** (TCP): `8089` CoT over TLS, `8443` Marti API, `8446` enrollment, and `443` (or `8080`) for the web app.
  Optional: `64738` Mumble (TCP+UDP).
- **Phones** with ATAK-CIV (Android, Google Play) or iTAK (iOS, App Store). WinTAK should work too.

## 2. Install

Download the binary for your machine from the [latest release](https://github.com/phendriksnl/skirmtak/releases/latest):
`skirmtak-x86_64` (most servers and PCs) or `skirmtak-aarch64` (Raspberry Pi 4/5, ARM servers). They are static
Linux binaries; nothing else needs to be installed.

```sh
curl -LO https://github.com/phendriksnl/skirmtak/releases/latest/download/skirmtak-x86_64
sudo install -m 755 skirmtak-x86_64 /usr/local/bin/skirmtak

# a user and a home for the data
sudo useradd -r -m -d /var/lib/skirmtak skirmtak
sudo -u skirmtak skirmtak --config /var/lib/skirmtak/skirmtak.toml init --hostname tak.yourteam.org
```

Run it as a service with the unit in [`deploy/skirmtak.service`](../deploy/skirmtak.service):

```sh
sudo curl -o /etc/systemd/system/skirmtak.service https://raw.githubusercontent.com/phendriksnl/skirmtak/main/deploy/skirmtak.service
sudo systemctl daemon-reload && sudo systemctl enable --now skirmtak
journalctl -u skirmtak -f      # the log shows the setup code you need in step 4
```

Everything SkirmTAK stores lives in `/var/lib/skirmtak/`: the settings (`skirmtak.toml`) and `data/` with the SQLite
database, the certificate authority (`data/ca/`) and uploaded files.

Texts the server itself sends to phones and Mumble (chat notifications, channel names, data package names) are
English by default; set `language = "nl"` in `skirmtak.toml` (or ⚙ Settings → 🌐 Server) for Dutch.

> **Firewall:** open 8089, 8443 and 8446 to the internet. Keep the web port (8080) closed and put HTTPS in front of it (next step),
> or open it only on your LAN.

## 3. HTTPS for the web app

The TAK ports use SkirmTAK's own certificates; you don't need to do anything for them. The web app on port 8080 speaks
plain HTTP, so put a reverse proxy with a real certificate in front of it. With [Caddy](https://caddyserver.com) that's
three lines:

```
tak.yourteam.org {
	reverse_proxy 127.0.0.1:8080
}
```

Caddy fetches a Let's Encrypt certificate by itself. nginx or Traefik work the same way (WebSockets must be allowed: the
live map uses `/api/live`).

**Tip:** give SkirmTAK the same Let's Encrypt certificate for the enrollment port, so QR enrollment works without a
certificate warning on the phone: set `ca.public_cert` and `ca.public_key` in `skirmtak.toml` to the `fullchain.pem`
and private key. See [Phones](PHONES.md#enrolling-via-qr-and-the-certificate-on-8446).

## 4. Setup wizard

Open `https://tak.yourteam.org`. As long as there is no administrator, the web app starts the **setup wizard**. It asks
for the setup code from the log (also in `data/installatiecode`), then:

1. **Server**: the name phones use to reach the server (it goes into the server certificate), plus extra names/IPs.
2. **Administrator**: your own account.
3. **Options**: TCP without TLS (LAN only), public spectator view, voice, and so on.
4. **Players**: paste a list of callsigns with their team, e.g. `viper Blue`, `hawk Red`. SkirmTAK creates the accounts and
   shows a QR code per player.

After a restart the server certificate has the right name. You can change everything later under **⚙ Settings**.

The web app follows your browser's language (English or Dutch); the 🌐 button at the top right switches. Under
**⚙ Settings → 🗺 Web and fields** you can set the name shown in the app (*name in the web app*), e.g. your team's name.

## 5. Teams and groups

**Groups** decide who sees whom. Players in group `Blue` see each other's positions, markers and chat; players in `Red`
see theirs. Group `*` is the **command post**: it sees everything (game master, organisers). A player can be in more than
one group. No group at all means the public group `__ANON__`.

Separate from groups is the **ATAK team colour and role** (the coloured dot and the role icon in ATAK). Set them per player
under **👥 Players** (columns *ATAK team* and *ATAK role*), or once for *everyone*. SkirmTAK pushes them to ATAK as a
**device profile** every time the phone connects; the 📲 button sends it right away.

Account roles: **admin** (everything), **user** (player: own account and phone), **viewer** (sees everything in the web app,
changes nothing; for spectators and demos).

## 6. Phones

The quickest way, per player: **👥 Players → 📱 pair**, or the player does it themselves under **👤 My account → 📱 Pair phone**.

- **ATAK:** Settings → Network Preferences → Quick Connect → scan the QR code. ATAK enrolls itself.
- **iTAK:** Settings → Network → Servers → + → Scan QR; enter the pairing code as the password.
- **No QR at hand?** The 🔗 tab gives a link to a pairing page; send it by WhatsApp or email. The player opens it on the phone
  and taps the package for ATAK or iTAK.

A pairing code works for 24 hours, three times, and never exposes the real password. Details and iOS peculiarities:
[Phones](PHONES.md).

Lost or stolen phone? **📡 Connections → 🚫 block** (by device id: the connection is closed and enrollment refused), and
revoke the player's certificate under **🔐 Certificates**.

## 7. Before the game

- **Field kit:** under **🗺 Map packages** pick the field and press **📲 to all phones**. Phones get an offline aerial photo,
  the field boundary, spawns and objectives as an ATAK data package, so the map works without mobile data.
  Your own field: see [Maps](MAPS.md).
- **Welcome message:** **⚙ Settings → Welcome message**, one line per group (`Blue = Meet at spawn NW`). Each phone gets it
  as a private chat when it connects (at most once per 12 hours).
- **Voice (optional):** players install Mumla (Android) or Mumble (iOS/PC) and log in with their SkirmTAK account on port
  64738. Channels per team plus a command channel. See [Voice](VOICE.md).
- **LoRa (optional):** a Meshtastic node on the server (USB or Wi-Fi) brings players without coverage onto the map. See
  [Meshtastic](MESHTASTIC.md).
- **Radio (optional):** an RTL-SDR stick listens to all PMR446 channels; the command post hears it live and recordings are
  kept. See [Voice](VOICE.md).
- **Test:** two phones in different groups: they should not see each other; the command post sees both.

## 8. Game day

The **🗺 Map** is the command post's view; **📣 Command post** has the chat.

| You want to | Do |
|---|---|
| Talk to everyone / one team / one player | 📣 Command post → choose the recipient, type, Enter |
| Put an objective or enemy on all maps | right-click on the map → marker type, name → *Place* |
| Point at a spot for everyone ("go there") | right-click → **👉 Point out** (shows on every phone for 5 minutes) |
| See how far and in which direction | **📏 measure**, click A and B |
| Keep a player in view | click the player → **🎯 follow on map** |
| Start/stop the game or warn everyone | 📣 Command post → **Broadcast / alert** (e.g. *Ring The Bell*) |
| Remove a marker from all phones | click it → *Delete for everyone* |

Unread chat shows as 💬 on the Command post tab. Emergencies from players (ATAK's 911 button) appear as a pulsing ring.

## 9. Afterwards

- **⏪ replay** (on the map): pick the day, press ▶ and choose a speed. You see every player and marker as it was, with
  the chat of that moment. Great for the debrief.
- **⬇ GPX** in the replay panel: everyone's tracks for Google Earth, QGIS or Strava.
- History is kept for 30 days by default (`cot.history_days`).

## 10. Updates and backups

**Update:** download the new binary, replace `/usr/local/bin/skirmtak`, `systemctl restart skirmtak`. Phones reconnect
by themselves.

**Backup:** stop the service and copy `/var/lib/skirmtak/` (or use `sqlite3 data/skirmtak.db ".backup …"` while it
runs). Keep `data/ca/` safe: with it, all existing phone certificates stay valid on a new server.

## 11. Troubleshooting

| Symptom | Likely cause |
|---|---|
| Phone can't connect at all | port 8089 not open, or the server name in the certificate doesn't match (check ⚙ Settings → Server, restart after changing) |
| QR enrollment gives a certificate error | no public certificate on 8446: use the package from the pairing page, or set `ca.public_cert` |
| iTAK refuses the package | open the **iTAK** package, not the ATAK one; see [Phones](PHONES.md) |
| Players see the other team | check groups under 👥 Players; `*` sees everything |
| Phone connects, then drops after a while | mobile network or battery saver; ATAK pings every ~15 s, SkirmTAK drops silent connections after 2 minutes |
| A new ATAK version won't stay connected | try turning off *TAK Protocol v1 (protobuf)* under ⚙ Settings → CoT and report it in Issues |
| Web app shows "offline" | the reverse proxy doesn't pass WebSockets (`/api/live`) |

Still stuck? Open an [issue](https://github.com/phendriksnl/skirmtak/issues) with the log (`journalctl -u skirmtak`) and
your ATAK/iTAK version.

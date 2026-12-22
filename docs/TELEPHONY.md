# Telephony on the field: SIP next to TAK and Mumble

> Status: **idea**. Roadmap: <https://roadmap.skirmtak.com/#telephony>. Dutch: [nl/TELEFONIE.md](nl/TELEFONIE.md).

![Diagram: SkirmTAK with a SIP module next to TAK, Mumble and Flows; around it DECT handsets for marshals, players' phones, loudspeakers and field telephones as objectives](img/roadmap/telephony.svg)

SkirmTAK already has its own Mumble server, emergencies, broadcasts and (soon) Flows and a scoreboard. Add a phone
system and ordinary phones, DECT handsets, old field telephones and loudspeakers become part of the game and of safety.

## Ideas

| # | Idea | What it gives | Effort |
|---|---|---|---|
| T1 | **Dial into a team channel** (SIP ⇄ Mumble): every Mumble channel gets an extension | Listen and talk from a DECT handset, a SIP app or a normal phone. Push-to-talk with a key (`*`) | 3–5 d |
| T2 | **SOS as a phone round** | Emergency in ATAK → SkirmTAK calls the nearest marshal, then the next, then first aid. Spoken message with sector and callsign; press 1 = "I'm going". Who goes shows up in ATAK and on the TV | 2–3 d |
| T3 | **Marshals with DECT handsets** | A SIP-DECT base station at the command post. Handsets are rugged, last days on a battery and need no smartphone. DECT is licence-free | 1 d (setup) |
| T4 | **Loudspeaker paging** (SIP paging) | Horns at spawns and the car park: ENDEX, "5 minutes left", a siren on a capture. From the app, the scoreboard or Flows | 1–2 d |
| T5 | **Field telephone as an objective** | An old telephone with an ATA in a bunker. Pick up, enter the code → the objective is your side's (scoreboard). Or: "call HQ for intel" plays a recorded briefing or a grid reference | 1–2 d (on top of the scoreboard) |
| T6 | **Speech to text** | A spoken report ("enemy at the bridge, four") is transcribed offline (Whisper) and arrives as a GeoChat message | 2 d |
| T7 | **Command post on one number** | The organiser or people at home call one normal number (SIP trunk) and reach the command post, with a menu | 1 d |
| T8 | **One account, one QR** | The QR that pairs ATAK also sets up a SIP app (e.g. Linphone). Same username and password, later via LDAP | 1 d |
| T9 | **Listen to PMR by phone** | What SkirmTAK already receives from PMR446 can be dialled as a listen-only channel. Transmitting needs a type-approved radio | ½ d |

## Building it in two steps

1. **Proof with a separate PBX.** rustpbx (MIT, Rust) or Asterisk next to SkirmTAK, with a SIP trunk in between.
   SkirmTAK gets a small SIP client that bridges a Mumble channel or a broadcast. Quick to test.
2. **Inside the binary.** A small SIP module on top of `rsipstack` (MIT, the library rustpbx uses): registrar,
   an extension per callsign and per channel, Opus ⇄ G.711, DTMF. Speech with Piper (text to speech) and Whisper
   (speech to text), both offline. It stays one static binary, also on the field node.

## Honest notes

- SkirmTAK **never dials emergency services itself**. That stays a human decision; the app can log "112 called at 14:02".
- A SIP trunk to normal numbers costs a few euros a month plus call costs.
- Record calls only if everyone knows beforehand. Proposal: no recording by default, except spoken reports (T6).
- Coverage: DECT reaches roughly 300 m outdoors per base station; several bases are possible. Beyond that, 4G, PMR
  and LoRa remain.

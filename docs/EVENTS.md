# Event mode: the field runs one server, every team links its own

> Status: **concept**. The basis (federation: one link between two SkirmTAK servers) exists, see
> [FEDERATION.md](FEDERATION.md). Dutch version: [nl/EVENEMENT.md](nl/EVENEMENT.md). Roadmap:
> <https://roadmap.skirmtak.com/#events>.

![Diagram: an event server at the organiser with game control, scoreboard and marshals; team servers link to it with one connection each](img/roadmap/event-federation.svg)

## The idea

The organiser of a field or event runs a SkirmTAK **event server**. Teams that already have their own SkirmTAK link
their **team server** to it with one connection. Teams without a server and walk-ins connect their phones straight to
the event server.

- **Game control** sees every player of every team on one map, gets emergencies and "medic" instantly, and runs the
  clock, phases and ENDEX for the whole field.
- **Marshals** use ATAK or iTAK on the event server: they see everyone, the nearest SOS first, and have their own
  Mumble channel.
- **The scoreboard** tracks objectives, captures and points per team, on a TV at the command post and live in the
  teams' apps.
- **Every team keeps its own server**: own accounts, own chat, plans and markers, own voice, PMR and LoRa. What a team
  shares is set by link rules that the event server enforces.

## What goes where

| What | From → to | Who sees it |
|---|---|---|
| Player positions | team → event | game control and marshals; teams on the **same side** if agreed (see below); **never** the other side |
| Emergency, medic, "player hurt" | team → event | marshals, instantly, with location |
| Objective claim ("B is ours") | team → event | game control confirms, then the scoreboard |
| Chat to game control | team → event | game control |
| Clock, phase, start, ENDEX, cease fire | event → all teams | every phone of every team (as an alert) |
| Field kit: boundary, spawns, objectives, no-go zones | event → all teams | everyone |
| Score and captured objectives | event → all teams | everyone |
| Marshal positions (optional) | event → all teams | everyone, so you can find a marshal |
| Chat, markers and plans inside a team | stays on the team server | that team only |

### Sides: red and blue across teams

Big games are often two sides, red against blue, each made of several teams. If game control and the teams want it,
the event server puts teams on a **side**. Teams on the same side then see each other's players on the map, in their
side colour with the team name attached (`viper@pewpatrol`), and can share a side channel for chat and voice. A side
works as one big team, while every team keeps its own server, accounts and internal chat.

- Game control assigns teams to sides per game (in the app or via the field kit) and can switch them per round.
- Each team switches sharing with its side on in its own rules. Nothing crosses without consent from both.
- What goes to your own side: positions, markers a team shares "with the side", side chat. Plans and internal chat
  stay on the team server.
- Nothing ever goes to the other side, not even indirectly: the event server checks every message for its side.

A team can share less (minimum: receive emergencies and ENDEX). The organiser can require rules, for example
"sharing positions is mandatory for safety". After the event, game control gets the full replay; each team gets its
own part plus objectives and score.

## Why

- **Safety:** marshals see where an injured player is, also from a team they don't know.
- **Fair:** one team's plans never reach another team. The server enforces this; it doesn't depend on promises.
- **Less hassle at the gate:** teams with their own server pair nothing new. Their phones stay on their own server;
  only walk-ins scan a QR for a guest account.
- **Scoreboard and show:** a TV with score and clock, a siren on a capture (Flows), a public map for spectators with
  counts per sector instead of names.
- **Works without internet:** the event server can sit at the field (mini PC or field node) with its own Wi-Fi; team
  servers link over 4G/5G or that Wi-Fi.

## What exists and what is missing

| Part | Status |
|---|---|
| Federation: one WebSocket per link, buffering, voice, video, loop-free | done |
| Several servers linked to one central server | done (no rules yet: everything is shared) |
| Team server keeps its own accounts and CA (`accounts = false`) | done |
| **Rules per link:** what may go across, visible to whom (positions only for game control/marshals) | to build, 2–3 days |
| **Team namespace:** `viper@pewpatrol`, no clashing callsigns or uids | to build, 1 day |
| **Sides** (red/blue across teams): assignment per game, sharing positions and side chat within a side | to build, 1–2 days (on top of the link rules) |
| **Marshal role** with its own group, Mumble channel and "nearest SOS" | to build, 1 day |
| **Scoreboard:** objectives with owner and time, points, confirming claims, rules via Flows | to build, 3–4 days |
| Clock, phases and ENDEX to all teams | partly (ENDEX/broadcast exists; clock and phases new), 1 day |
| Wallboard and public map | planned in the new web app |
| Guest accounts by QR at the gate | planned |
| Link token per team as a QR, invitations from the event server | to build, ½ day |

Roughly two to three weeks of work for a first version that can be tested at a real event.

*English · [Nederlands](nl/DRONE.md)*

# Drone link: fly and watch from the web app

A drone app (for example a phone next to a Wi-Fi toy drone) connects **outbound** to skirmtak over a WebSocket.
Players watch the live view in a draggable window, and **one pilot at a time** controls the drone from the web app.
Nothing has to be reachable on the phone side, so it works over 4G/5G.

| What | How |
|---|---|
| Drone side | WebSocket `wss://tak.example.org/api/drone/<name>/link`, logged in as a player (Basic auth, session or `?token=`). Viewers cannot link a drone. |
| Pilot / viewers | 🎥 Video → **Drones** → ✈ *Fly / watch*: opens `/drone/<name>/` in a draggable window over the map |
| Status | `GET /api/drone` (also included in `GET /api/video` as `drones`) |

Each stream in 🎥 Video also has a **Window** button that opens the live player in a draggable, resizable window
over the map, so you can keep using the other tabs.

## Protocol

Text lines, one per WebSocket message.

**Drone → skirmtak** (status, shown to everybody): `toegestaan on|off` (the drone side allows remote control),
`video <stream>` (MediaMTX stream with the camera), `armed`, `disarmed`, `link up|lost`,
`failsafe ok|neutral|landing`, `status <hex> model=<n> …`, `error <text>`.

**Pilot → skirmtak**: `claim` (take control if nobody has it), `release`, `echo <n>` (round-trip time), and control
lines. skirmtak only forwards control lines from the current pilot, only while the drone side reports
`toegestaan on`, at most 60 per second, and only these:

```
arm | disarm | ping | takeoff | land | stop | calibrate
sticks <roll> <pitch> <throttle> <yaw>      # 0–255, 128 = centre
flip forward|back|left|right
headless on|off | hold on|off
lens front|bottom
```

When the pilot disconnects or releases control while the drone is armed, skirmtak sends `land`.

## Safety

Safety lives on the drone side, not in the network: the reference implementation (the `kyufo` crate for KY UFO
Wi-Fi drones) centres the sticks after 0.3 s without input, lands after 1.5 s and switches control off after 6 s.
The web page sends stick values 20 times per second while you are pilot and the page is visible; hiding the page
sends `land`. Video over the internet lags by roughly half a second or more: fly only within line of sight, keep the
physical transmitter at hand and follow local drone rules.

## Pilot page

Mouse/touch sticks (mode 2), keyboard (W/S throttle, A/D yaw, arrow keys pitch/roll, T take-off, L land) and
gamepads (left stick throttle/yaw, right stick pitch/roll, Start take-off, Select land, LB+RB emergency stop).
Arming needs a one-second press. The emergency stop cuts the motors.

*[English](../DRONE.md) · Nederlands*

# Drone-link: vliegen en meekijken vanuit de webapp

Een drone-app (bijvoorbeeld een telefoon naast een wifi-speelgoeddrone) verbindt **uitgaand** via een WebSocket met
skirmtak. Spelers kijken mee in een versleepbaar venster, en **één piloot tegelijk** bestuurt de drone vanuit de
webapp. Aan de telefoonkant hoeft niets bereikbaar te zijn, dus het werkt ook via 4G/5G.

| Wat | Hoe |
|---|---|
| Drone-kant | WebSocket `wss://tak.example.org/api/drone/<naam>/link`, ingelogd als speler (Basic-auth, sessie of `?token=`). Kijkers kunnen geen drone koppelen. |
| Piloot / kijkers | 🎥 Video → **Drones** → ✈ *Vliegen / meekijken*: opent `/drone/<naam>/` in een versleepbaar venster boven de kaart |
| Status | `GET /api/drone` (ook in `GET /api/video` als `drones`) |

Elke stream in 🎥 Video heeft ook een knop **Venster**: de livespeler in een versleepbaar en schaalbaar venster
boven de kaart, zodat je de andere tabbladen kunt blijven gebruiken.

## Protocol

Tekstregels, één per WebSocket-bericht.

**Drone → skirmtak** (status, zichtbaar voor iedereen): `toegestaan on|off` (de drone-kant staat besturing op afstand
toe), `video <stream>` (MediaMTX-stream met het camerabeeld), `armed`, `disarmed`, `link up|lost`,
`failsafe ok|neutral|landing`, `status <hex> model=<n> …`, `error <tekst>`.

**Piloot → skirmtak**: `claim` (besturing overnemen als niemand bestuurt), `release`, `echo <n>` (rondreistijd) en
besturingsregels. skirmtak geeft alleen regels van de huidige piloot door, alleen zolang de drone-kant
`toegestaan on` meldt, hoogstens 60 per seconde, en alleen deze:

```
arm | disarm | ping | takeoff | land | stop | calibrate
sticks <roll> <pitch> <throttle> <yaw>      # 0–255, 128 = midden
flip forward|back|left|right
headless on|off | hold on|off
lens front|bottom
```

Verbreekt de piloot de verbinding of geeft hij de besturing vrij terwijl de drone gewapend is, dan stuurt skirmtak
`land`.

## Veiligheid

De veiligheid zit aan de drone-kant, niet in het netwerk. De referentie-implementatie (de crate `kyufo` voor KY UFO-
wifidrones) zet de sticks na 0,3 s zonder invoer in het midden, landt na 1,5 s en schakelt de besturing na 6 s uit.
De webpagina stuurt 20 keer per seconde stickwaarden zolang je piloot bent en de pagina zichtbaar is; verberg je de
pagina, dan volgt `land`. Video via internet loopt ongeveer een halve seconde of meer achter: vlieg alleen binnen
zicht, houd de fysieke zender bij de hand en volg de regels voor drones.

## Vliegpagina

Sticks met muis of touch (mode 2), toetsenbord (W/S gas, A/D draaien, pijltjes vooruit/opzij, T opstijgen,
L landen) en gamepad (linkerstick gas/draaien, rechterstick vooruit/opzij, Start opstijgen, Select landen, LB+RB
noodstop). Wapenen vraagt een druk van één seconde. De noodstop zet de motoren uit.

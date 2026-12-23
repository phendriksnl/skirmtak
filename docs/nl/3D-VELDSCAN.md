# 3D-veldscan met Gaussian splatting

**Idee en verkenning · 23 december 2026 · branch `idee-3d-veldscan`**

## Aanleiding

Van een speelveld zijn twee testscans gemaakt met een **XGRIDS PortalCam** (lidar en camera). Ze zijn als Gaussian splatting te bekijken in de online viewer van XGRIDS. De scans laten bos, pallet-barricades en containers zien. Op open stukken ziet het er goed uit. Tussen dunne boompjes, in de verte en op plekken waar snel of heen en weer gelopen is, ontstaan vlekken, ‘wolken’ en gaten. De maker wil in het voorjaar opnieuw scannen: op een droge, lichte dag, rustiger en in drie delen die daarna worden samengevoegd.

De links en de naam van de maker staan bewust niet in deze publieke repository.

## Stand 23 december 2026: eerste uitwerking

Met toestemming van de maker zijn de twee scans in een aparte, niet-publieke werkmap verwerkt, met een afgeschermde website voor de maker en de veldleiding. Wat werkt:

- **Omzetting** met SplatTransform naar Streamed SOG: per scan circa 400 MB, 7 detailniveaus, ongeveer 2,5 minuut op de CPU.
- **Automatische georeferentie** zonder controlepunten: de hoogtekaart van de scan is via gemaskeerde kruiscorrelatie vergeleken met AHN (0,5 m), voor elke hoek in stappen van 0,25°. Daarna volgt de hoogte op het AHN-maaiveld. De twee scans blijken de west- en de oosthelft van het veld te zijn. Samen dekken ze circa 6.600 m², tegenover 7.000 m² opgegeven. Nauwkeurigheid circa 0,5–1 m.
- **Kaartlagen in RD** met world files: scans op de luchtfoto, een bodemmozaïek waarop paden en barricades onder het bos zichtbaar zijn, en een gatenkaart per m² (circa 9% gat en 15% dun, vooral aan de randen).
- **Browserviewer** met de PlayCanvas Engine (MIT): beide scans samen op hun echte plek, met een detailkeuze voor telefoon of pc.

Nog open: fijne uitlijning in de overlap, opschonen (lucht en losse wolkjes), MBTiles-export naar SkirmTAK/ATAK en `/3d/{veld}` in SkirmTAK.

## Wat de testscans technisch zijn

| Eigenschap | Scan 1 | Scan 2 |
|---|---|---|
| Formaat | XGRIDS LCC 5.0 (`PortalCam`, `COMPRESS`) | idem |
| Splats (fijnste niveau) | 17,1 M (33,9 M over 7 LOD-niveaus) | 20,1 M (39,8 M over 7 niveaus) |
| Afmeting | ca. 133 × 110 × 22 m | ca. 137 × 119 × 24 m |
| Data | ca. 1,1 GB splats + 27 MB botsingsmodel | ca. 1,3 GB + 26 MB |
| Georeferentie | geen (`epsg: 0`, lokale coördinaten) | geen |

De viewer laat de gegevens per tegel van 30 × 30 m en per detailniveau binnenkomen. Daardoor is hij snel, ook op een telefoon. Er zit een botsingsmodel bij, zodat je erdoorheen kunt lopen, en een omgevingslaag voor de lucht.

## Wat er mogelijk is

### 1. Eigen online viewer (snel haalbaar)

- **[SplatTransform](https://github.com/playcanvas/splat-transform)** (MIT) leest LCC en LCC2. Het zet die om naar **Streamed SOG**: sterk gecomprimeerd, met detailniveaus en tegels. Het kan ook een **zelfstandige HTML-viewer**, een **voxel-botsingsmodel** en **WebP-renders** maken.
- **[SuperSplat](https://superspl.at)** (MIT) is een editor in de browser. Daarmee kun je losse wolkjes weghalen, de scan bijsnijden tot het speelveld, uitlijnen en scans samenvoegen.
- **Viewer in SkirmTAK:** de gegenereerde viewer als statische pagina `/3d/{veld}` achter de bestaande login. Dat gaat net als de Flows-editor in een overlay vanuit de kaart of de Wallboard. Een eigen renderer is later mogelijk met **[Spark](https://github.com/sparkjsdev/spark)** (MIT, three.js) of in Rust met **[Brush](https://github.com/ArthurBrussee/brush)** (Apache-2.0). Brush gebruikt wgpu en draait in de browser, net als onze egui-webapp.
- **Opslag:** reken op enkele honderden MB per veld na compressie. Dat wordt grotendeels per tegel geladen, niet in één keer. De schijf van hetzner is krap; bewaar het daarom op de veldserver of in een aparte opslag.

### 2. Koppelen aan de SkirmTAK-kaart

- **Georeferentie:** kies drie of meer herkenbare punten, zoals hoeken van containers of paden, op de PDOK-luchtfoto of in de open **AHN-hoogtedata**. Dan berekent SkirmTAK de omzetting van lokale coördinaten naar RD/WGS84. Zo komen spelers, velden, spawns en markeringen op de goede plek in 3D.
- **3D-replay:** speel afgelopen potjes af met sporen en LifeState in de scan, voor de nabespreking en de Wallboard.
- **Briefing:** vlieg een vaste camerabaan langs de objectives als intro op de Wallboard of in een Mission Package.
- **Marshalhulp:** bekijk vanaf een gemelde positie wat er in de buurt ligt. Zichtlijnen en dekking zijn te berekenen met het botsingsmodel.
- **2D-afgeleiden voor ATAK:** een orthofoto van bovenaf als MBTiles-overlay en een hoogtekaart of obstakelkaart. Dat werkt meteen in ATAK en de bestaande kaart, ook zonder 3D op de telefoon. In de winter helpt bladloos bos daarbij.

### 3. Gaten vullen met AI (experimenteel)

| Aanpak | Wat het doet | Opmerking |
|---|---|---|
| **Beter opnieuw scannen** | Rustig lopen, overlappende lussen, drie delen en extra ronde langs randen | Verreweg de grootste winst; voorkomt de meeste gaten |
| **Opschonen** | Wolkjes, lucht-splats en bewegende mensen verwijderen (SuperSplat, filters in SplatTransform) | Zonder AI, open source |
| **Samenvoegen** | De drie scans uitlijnen op gemeenschappelijke punten en samenvoegen; overlap verdunnen | Handmatig met hulp van het botsingsmodel en de puntwolk |
| **Diffusie-herstel** | Een model maakt van slechte tussenbeelden betere beelden en traint de splats daarop bij (bijvoorbeeld Difix3D+, 3DGS-Enhancer) | Vult kleine gaten en vage plekken; verzint ook details. Licenties zijn vaak alleen niet-commercieel en er is een GPU nodig |
| **Inpainting per object** | Een gemarkeerd gebied opnieuw laten genereren, zoals een barricade die half ontbreekt | Werkt op kleine, duidelijke stukken; niet voor grote bosdelen |

AI-aanvullingen zijn **geen meting**. Markeer ze in de viewer als ‘aangevuld’ en gebruik ze niet voor zichtlijn- of afstandsberekeningen. Draai ze als losse stap buiten de SkirmTAK-binary, zodat `MIT OR Apache-2.0` intact blijft.

## Randvoorwaarden

- **Toestemming en eigendom:** de scans zijn van de maker en het veld. Gebruik ze alleen met hun toestemming en werk met de **originele export** uit LCC Studio (LCC/LCC2 of PLY). Haal ze niet uit de online viewer.
- **XGRIDS-voorwaarden:** het LCC-formaat vraagt bij verspreiding om de bronvermelding *“Data Organization Format originated from XGRIDS”*. Na omzetting naar SOG of PLY de voorwaarden van de export opnieuw controleren.
- **Privacy:** mensen, kentekens en gebouwen buiten het veld uit de scan halen of vervagen. Zet de 3D-viewer standaard achter de login. Alleen een publieke versie maken als het veld daarmee instemt.
- **Veiligheid:** de scan is een momentopname. Barricades verschuiven en begroeiing verandert. Toon de scandatum.

## Voorstel voor de stappen

1. **Toestemming en export** van de huidige twee scans vragen, ook al zijn ze nog niet perfect, om de werkwijze te testen. Bij de nieuwe scan in het voorjaar ook de ruwe export en enkele herkenbare referentiepunten vastleggen, liefst met GPS.
2. **Lokale proef:** omzetten naar Streamed SOG en meten wat dat kost aan grootte, laadtijd en frames per seconde op telefoon en laptop. Eén keer opschonen in SuperSplat.
3. **Viewerpagina** `/3d/{veld}` achter de login, met een knop *3D* bij een veld op de kaart.
4. **Georeferentie** met drie punten, waarna live spelers en markeringen in 3D verschijnen.
5. **Afgeleiden:** orthofoto-MBTiles voor ATAK, daarna 3D-replay en briefingvlucht op de Wallboard.
6. **AI-herstel** alleen als losse proef op een kopie, met een duidelijke markering en na een licentiecheck.

## Tips voor de volgende scan

- Langzaam lopen met een constant tempo. Dezelfde route niet kriskras herhalen, maar in nette lussen met overlap.
- Per deel van ca. 50 × 50 m beginnen en eindigen op hetzelfde punt (loop closure). Laat tussen de delen 5–10 m overlap.
- Dunne takken en boompjes van meerdere kanten en op verschillende hoogtes meenemen.
- Een gelijkmatig bewolkte dag geeft minder harde schaduwen dan felle zon.
- Geen mensen of bewegende objecten in beeld.
- Zet 3–4 vaste, goed zichtbare markers neer, bijvoorbeeld een bord met nummer, en meet die in met GPS. Dat maakt samenvoegen en georefereren veel makkelijker.

# Sprint 28 — OpenMANET/Deck-prioriteit & drie-server uitvalproef

22 december 2026 · Branch `sprint28-federatie-uitval`

## Wat is toegevoegd

1. **SQLite-opslag voor evenementkoppelingen (`evenement_koppelingen`)**
   - `Db::evenement_save` en `Db::evenement_load` bewaren koppelregels duurzaam over serverherstarts.
   - `POST /api/evenement/verbinden` slaat elke nieuwe koppeling direct op in SQLite.

2. **`PrioriteitOutbox` (OpenMANET / HaLow / LoRa store-and-forward)**
   - Strikte prioriteitsvolgorde voor smalle of wegvallende links:
     1. **Veiligheid** (`SOS`, `medic`, `CEASE FIRE`, `ENDEX`)
     2. **Chat** (`ChatKant`, gededupliceerd op `msg_id`)
     3. **Markers** (`MarkerKant`)
     4. **Posities** (**alleen de nieuwste** positie per `uid`, zodat er nooit een verouderde backlog ontstaat)
   - Handhaaft `mag_doorsturen()` vóór elk bericht in de wachtrij: interne teamchat verlaat de teamserver nooit en tegenpartijen krijgen nooit elkaars posities of tactische markers.

3. **Deterministische drie-server uitvalproef (`evenement::tests::drie_servers_90s_uitval_en_herstel`)**
   - Simuleert **Team Blauw**, **Team Rood** en **Evenement (leiding)** tijdens **90 seconden verbindingsverlies**.
   - Verifieert: SQLite-herstel na herstart, 5× positie-updates gereduceerd tot `t=90`, dubbele SOS geweigerd, SOS als eerste afgeleverd na herstel, nul lekkage van interne chat en nul lekkage naar de tegenpartij.

## Nog te bewijzen in het veld
- Live koppeling met fysieke OpenMANET/HaLow-nodes en drie draaiende containers/servers over een echt netwerk met pakketverlies.

# MeshCore Open TAK koppelen aan SkirmTAK

**Onderzoek, voorstel en eerste implementatie (Sprint 37, β) · 23 december 2026 · lokaal getest, nog niet op apparatuur**

## Advies voor de veldproef

Laat één Android-telefoon met **MeshCore Open TAK** de posities van een team doorgeven aan de SkirmTAK-veldserver. Alleen deze telefoon heeft een IP-verbinding met de server nodig. Op het lokale veldnetwerk kan dat via wifi zonder internet. De andere deelnemers gebruiken een eigen MeshCore-companion met de app, of een compatibele zelfstandige radio. Gebruik één privékanaal per team en één actieve gateway per kanaal.

```text
Spelers met MeshCore → privékanaal → companion + Android-telefoon
                                               ↓ CoT via TLS met clientcertificaat
                                      SkirmTAK-veldserver → teamkaart en ATAK
```

Voorbeeld: drie spelers lopen buiten het wifibereik. De telefoon bij de veldpost ontvangt hun posities via MeshCore. De marshal ziet per speler waar en wanneer die voor het laatst is gemeld. Bij uitval van de telefoon blijft het meshteam lokaal werken. De veldpost laat zien dat de verbinding weg is en hoe oud de laatste posities zijn.

## Wat de bronnen bevestigen

| Onderdeel | Bevinding | Betekenis voor SkirmTAK |
|---|---|---|
| Radio | De app ondersteunt standaard MeshCore-companionfirmware via Bluetooth, USB of TCP. Teammodus vereist een privékanaal. Gewone MeshCore-chatclients hebben niet de volledige teamfuncties. | Geen speciale firmware of nieuwe serverdriver nodig voor de eerste proef. Een Meshtastic-radio met Meshtastic-firmware is geen MeshCore-companion. |
| TAK | De app importeert een verbindings-zip met `.pref`, clientcertificaat en truststore. De veldnamen passen bij die van SkirmTAK. | Probeer het **volledige verbindingspakket** met twee `.p12`-bestanden. Het inschrijfpakket alleen bevat nog geen persoonlijk clientcertificaat. Controleer certificaatketen en hostnaam. |
| Posities | De gids noemt circa 90 seconden bij beweging, 10 minuten in rust en een extra update na een scherpe draai. De onderzochte code geeft een positie 15 minuten geldigheid. De gateway vernieuwt zijn eigen TAK-positie ook elke 30 seconden. | Toon de leeftijd per speler. Een actieve gateway of een nieuw CoT-bericht bewijst geen nieuwe GPS-meting. |
| Chat en terugweg | In de onderzochte versie staat teamchat naar TAK GeoChat standaard **aan**. Posities terug naar de mesh staan standaard uit. De app beperkt teruggestuurde posities tot één per 30 seconden totaal en één per persoon per 5 minuten; chat tot één per 15 seconden. | Zet GeoChat en beide terugwegen expliciet uit voor de eerste proef. De limieten zijn bovengrenzen van de app, geen garantie dat er genoeg zendtijd is. |
| Veldfuncties | De app kent rollen, status, SOS, kaartpunten, routes, geofences, offline MBTiles, GPX en TAK-datapakketten. | Per objecttype controleren welke informatie aankomt. Een meshrol verleent geen serverrechten. ‘Need help’ is geen automatische LifeState-wijziging of bevestigde SOS. |
| Media | Spraakberichten tot 20 seconden en foto's worden aangekondigd en op verzoek opgehaald. MediaMesh vereist extra firmwareondersteuning. | Live spraak blijft via Mumble. De TAK-koppeling garandeert geen overdracht van deze bijlagen. Geen automatische koppeling met PMR. |

## Eerste uitbreiding: meerdere spelers achter één gateway

De app maakt per teamlid een CoT-positie van type `a-f-G-U-C` met `contact`, `__group` en een UID van de vorm `VOX-<key4>`. `VOX-` is hier een identificatiecode, onafhankelijk van de spraakschakelaar van een portofoon.

In SkirmTAK herkent [`Event::is_sa`](../../crates/skirmtak/src/cot.rs) dit als een eigen positie van een toestel. [`Hub::publish` en `identify`](../../crates/skirmtak/src/hub.rs) bewaren de laatste positie per UID, maar overschrijven bij elke dergelijke positie de UID en roepnaam van de verbinding. Bij verbreken wordt alleen de laatst gekoppelde UID afgemeld. Daardoor kunnen de lijst met verbonden toestellen en de bestemming van privéberichten afwijken van de kaart.

**Voorgesteld gedrag in Rust:**

1. **Expliciet gatewayaccount.** Een beheerder koppelt één apart account en clientcertificaat aan een evenement en één groep. Geen `*` of beheerrechten. Activeer deze modus alleen voor een geregistreerde gateway, nooit op basis van een roepnaam, teamkleur of UID-prefix.
2. **Houd verbinding en spelers apart.** Registreer de telefoon als één verbinding en bewaar per evenement, team en bron-UID een afzonderlijk kaartobject. Houd de oorspronkelijke UID bij voor verwijzingen. Meld conflicten tussen bronnen; voeg spelers nooit uitsluitend op roepnaam samen. Pas dezelfde vertaling toe op alle ondersteunde verwijzingen.
3. **Begin met alleen posities.** Filter voor publicatie in de hub. Blokkeer gerichte berichten in beide richtingen, chat, verwijderingen, onbekende objecten en terugsturen naar de mesh. Controleer ook replay, live webupdates en federatie. In de huidige hub volgt gerichte aflevering een eigen route via UID of roepnaam; groepskeuze alleen is hiervoor onvoldoende.
4. **Maak uitval zichtbaar.** Bij verbreken krijgt de gateway de status offline. Toon bij de spelers ‘laatst ontvangen’ en markeer de bron als offline. Verwijder verlopen posities uit de actuele kaart en replay. Een vertraagd bericht mag een nieuwere positie niet vervangen.
5. **Beperk gegevensdeling.** Alleen deelnemers die instemmen met doorgifte naar TAK. Houd het proefkanaal exclusief voor hen. Geen publieke profielen, publieke kaart, automatische koppeling aan een spelersaccount of opslag van kanaalsleutels op de server. Leg vooraf vast wanneer proefgegevens worden gewist.

### Wat de beheerder ziet

Onder **Mesh & LoRa** één compacte kaart per gateway, bijvoorbeeld:

> **Team Blauw · veldpost** — verbonden · 3 spelers · laatste bericht 12 s geleden  
> **Bravo** · laatst ontvangen 2 min geleden · batterij 62% · *Toon op kaart*  
> **Delta** · bron offline · laatste positie 8 min oud

Toon daarnaast aantallen ontvangen, verlopen, dubbele en geweigerde berichten. Laat ontbrekende batterij- of GPS-gegevens leeg. De kaart vermeldt ‘via MeshCore’ en maakt onderscheid tussen ontvangsttijd en meettijd. Signaalsterkte en radioverbinding alleen tonen als de bron die werkelijk levert.

## Sprint 37: wat er nu in SkirmTAK zit (β, standaard uit)

Branch `sprint37-meshcore`. De eerste fase verwerkt **alleen inkomende posities**. **Beta (CT 147) sinds 23-12-2026:** build `d3d6429`, gateway `mc-test` in aparte groep `MCTest` (evenement `beta1`) plus testontvanger `mc-ontvanger`; spelers in Blauw/Rood zien niets. Een synthetische positie kwam via `pewpatrol-demo.barfu.nl:18089` met certificaatcontrole aan als `MC · Testspeler` bij de ontvanger aan. Productie ongewijzigd. Terugzetten: `/usr/local/bin/pewpatrol.voor-meshcore` en `pewpatrol.toml.voor-meshcore`.

**Instellen** (alleen `server_admin`, via *Instellingen → Mesh (LoRa)* of `skirmtak.toml`; daarna herstarten):

```toml
[[meshcore]]
username = "mc-blauw"   # apart account, rol user, precies één groep
group = "Blauw"         # moet exact de enige groep van dat account zijn
event = "veld1"         # komt in de UID van elke speler
```

Maak daarna voor `mc-blauw` het **volledige verbindingspakket** (`.pref` + truststore + clientcertificaat) en importeer het in MeshCore Open TAK. Zet in de app **GeoChat** en **terugsturen naar de mesh** uit.

**Gedrag van de server** ([`meshcore.rs`](../../crates/skirmtak/src/meshcore.rs)):

| Regel | Uitwerking |
|---|---|
| Toegang | Alleen TLS met geldig clientcertificaat. Het account moet actief zijn, rol `user` hebben en exact de ingestelde groep. `*`, `__ANON__`, beheerrollen en extra groepen worden geweigerd. Inloggen via TCP/`<auth>` met een gatewayaccount verbreekt de verbinding. |
| Eén gateway per team | Een tweede gelijktijdige verbinding van hetzelfde account wordt geweigerd. Elk account en elke groep mag maar één keer in de configuratie staan. |
| Spelers apart | Elke `VOX-<8 hex>` wordt een eigen kaartobject `MC.<evenement>.<groep>.<key4>`. De verbinding zelf krijgt geen spelers-UID of roepnaam, zodat de verbindingenlijst en privéberichten niet worden verstoord. |
| Strenge invoer | Alleen `a-f-G-U-C` met geldige tijd, coördinaten, `contact` en `__group`. Chat, `marti`/bestemmingen, alarmen, onbekende elementen, ongeldige getallen, verlopen of meer dan 30 s toekomstige berichten worden geweigerd. Geldigheid maximaal 15 minuten. Blokkadelijst geldt voor ruwe en vertaalde UID. Maximaal 256 spelers per gateway, maximaal 16 kB per bericht. |
| Herbouwde CoT | De server bouwt elke positie opnieuw op met roepnaam `MC · <naam>` en opmerking `MeshCore`. Vrije tekst, rollen en kleur uit de app gaan niet door; de groep bepaalt de server. |
| Volgorde | Een dubbel of ouder bericht vervangt een nieuwere positie nooit en wordt geteld als *dubbel of ouder*. |
| Verdeling | Alleen naar lokale TAK/TLS-clients met exact die groep. Niet naar `*`-clients, TCP, federatie, MQTT, opslag/historie of de algemene berichtenbus. Er gaat niets terug naar de gateway. |
| Herstel | Bij verbreken wordt de gateway *offline*; geldige posities blijven tot ze verlopen en worden aan nieuwe clients van die groep opnieuw gestuurd (replay). Daarna kan de gateway opnieuw verbinden. |
| Eigen positie gateway | De 30-secondenpositie van de telefoon zelf wordt stil genegeerd. |

**Weergave:** `GET /api/meshcore` geeft per gateway status, tellers en actuele spelers. Alleen `server_admin` ziet alles; een `admin` ziet alleen gateways van een eigen groep. Het tabblad **Mesh & LoRa** toont een compacte kaart per gateway met verbonden/offline, tellers, roepnaam, ontvangen *n* s geleden, batterij en *Toon op kaart*. De beheerderskaart toont de spelers als cyaan stip met `MC · naam · leeftijd`; grijs als de gateway offline is.

**Getest (lokaal, fictieve accounts):**

- `cargo test -p skirmtak` (90 geslaagd, waarvan 3 MeshCore-tests): validatie, weigeringen, groepsisolatie, geen retour, verlopen, heraansluiten, eigen gatewaypositie.
- [`scripts/meshcore-e2e.sh`](../../scripts/meshcore-e2e.sh): echte server met certificaten via de inschrijfpoort. Drie spelers A → B → C → A over één TLS-verbinding: Blauw krijgt drie afzonderlijke objecten, Rood niets, geen ruwe XML, chat/gericht bericht geweigerd, status klopt (3 spelers, 4 verwerkt, 1 geweigerd, offline na verbreken), replay naar een nieuwe client, verbindingenlijst schoon, TCP-login geweigerd.
- `scripts/rooktest.sh` blijft groen; lichte build (`--no-default-features`) en de wasm-webapp compileren.

**Nog niet gedaan / bekende beperkingen:**

- Geen echte Android-telefoon, APK of companion-radio getest; het ontvangen formaat is afgeleid uit de broncode (`7cfd10b`).
- Spelers staan alleen in het geheugen: na een serverherstart zijn ze weg tot het volgende bericht. Bewust geen opslag of historie in deze fase.
- Commandopost-clients met groep `*` en de algemene live-webkaart krijgen de posities nog niet; alleen beheerders via `/api/meshcore` en ATAK-clients van de teamgroep.
- Wijzigen van de configuratie vereist een herstart.
- Geen pins, SOS, chat of retourverkeer (Sprint 38).

## Proefplan en beslismomenten

| Stap | Uitvoering | Geslaagd wanneer |
|---|---|---|
| 1. Lokaal, zonder radio | Stuur synthetische posities A → B → C → A over één testverbinding. Herhaal met een dubbele en een oudere positie. Gebruik een tweede testgroep als controle. | Eén stabiele gateway, drie afzonderlijke posities, geen teruglopende tijd en nul gebeurtenissen in de andere groep. Gewone ATAK-clients blijven werken. |
| 2. Afgeschermde beta | Gebruik een aparte testgroep en testcertificaat. Importeer de zip in Android, houd certificaatcontrole aan en gebruik de beta-host en -poort uit het pakket. Schakel lokale ATAK-multicast en de ATAK-plugin uit. | De app verbindt zonder uitzonderingen voor certificaten. Een ingetrokken certificaat wordt geweigerd. Geen teamchat of retourverkeer op het meshkanaal. |
| 3. Veldproef | Eén gateway en drie deelnemers, minimaal 30 minuten. Test bewegen, stilstaan, scherm uit, wifi uit en herstel. Noteer firmware, appbuild, batterijverbruik, gemiste updates en ouderdom per speler. | Gatewayuitval is zichtbaar, verlopen posities verdwijnen, na herstel ontstaan geen dubbele spelers. Rapporteer vertraging en verlies apart voor mesh en TAK. |
| 4. Optioneel vervolg | Test één pin met wijziging en verwijdering, daarna een oefenalarm met annulering. Voeg pas daarna beperkte teamchat toe. | Geen herhaallussen of dubbele SOS-taken. Een lokale bevestiging wordt niet als ontvangst door de afzender getoond zonder retourbevestiging. |

**Keuze na stap 3:** behoud de telefoon als gateway als achtergrondwerking en accuduur voldoen. Onderzoek anders een optionele Rust-adapter voor een USB- of TCP-companion op de veldserver. Controleer daarvoor eerst het teamberichtformaat: ondersteuning van de algemene MeshCore-companioninterface garandeert geen compatibiliteit met de teamfuncties van deze app.

**Randvoorwaarden:** gebruik voor de Nederlandse proef alleen passende EU/NL-radio-instellingen en controleer frequentie, zendvermogen en zendtijd. Neem de Amerikaanse MediaMesh-voorinstelling van 911,150 MHz niet over. De apprepository vermeldt MIT; beoordeel firmware, plugins, codecs en modelbestanden afzonderlijk voor distributie. Het voorstel vereist geen externe code in SkirmTAK en laat `MIT OR Apache-2.0` intact.

## Bronnen en afbakening

- [CascadiaMesh – MeshCore Open TAK user guide](https://cascadiamesh.org/meshcore-open-tak-user-guide/): bediening, teammodus, platformverschillen, TAK, media en radiovereisten.
- [Uitgaven](https://github.com/jade-on-mesh/meshcore-open-tak/releases) en [licentie](https://github.com/jade-on-mesh/meshcore-open-tak/blob/7cfd10b/LICENSE). Onderzochte momentopname: `99.0.5-tak`, build `1422`, commit `7cfd10b`. De release `latest-build` kan veranderen.
- [TAK-service](https://github.com/jade-on-mesh/meshcore-open-tak/blob/7cfd10b/lib/team/tak/tak_service.dart) en [CoT-vertaling](https://github.com/jade-on-mesh/meshcore-open-tak/blob/7cfd10b/lib/team/tak/cot.dart): import, standaardinstellingen, identificatie en vervaltijden.
- SkirmTAK: [verbindingspakket](../../crates/skirmtak/src/package.rs), [TAK-invoer](../../crates/skirmtak/src/stream.rs), [huidige Meshtastic-koppeling](MESHTASTIC.md) en [mobiele app](MOBIELE-APP.md).

Dit is een vergelijking van documentatie en broncode. Er is geen APK geïnstalleerd, geen MeshCore-apparaat aangesloten en geen interoperabiliteit met SkirmTAK aangetoond.

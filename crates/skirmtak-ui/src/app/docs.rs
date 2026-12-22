//! Tab Docs: ingebouwde kennisbank en naslagwerk in de SkirmTAK-webapp.
//!
//! Pagina's: Overzicht, CoT-types, MQTT & Props, Flows, Protocollen & Poorten, Radio & LoRa, Gast & Privacy.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum DocPagina {
    #[default]
    Start,
    Cot,
    Mqtt,
    Flows,
    Ingest,
    Iroh,
    Protocollen,
    Radio,
    GastPrivacy,
}

const DOC_PAGINAS: [(DocPagina, &str); 9] = [
    (DocPagina::Start, "Overzicht"),
    (DocPagina::Cot, "CoT-types"),
    (DocPagina::Mqtt, "MQTT & Props"),
    (DocPagina::Flows, "Flows"),
    (DocPagina::Ingest, "Ingest"),
    (DocPagina::Iroh, "P2P (iroh)"),
    (DocPagina::Protocollen, "Protocollen & Poorten"),
    (DocPagina::Radio, "Radio & LoRa"),
    (DocPagina::GastPrivacy, "Gast & Privacy"),
];

fn code_blok(ui: &mut egui::Ui, p: crate::stijl::Palet, code: &str) {
    egui::Frame::new()
        .fill(if p.donker { Color32::from_rgb(0x0d, 0x11, 0x14) } else { p.vlak2 })
        .stroke(egui::Stroke::new(1.0, p.rand))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add(egui::Label::new(RichText::new(code).monospace().size(12.5).color(p.tekst)).wrap());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                    if ui.small_button("📋").on_hover_text(t("Kopiëren")).clicked() {
                        ui.ctx().copy_text(code.to_string());
                    }
                });
            });
        });
}

fn tabel_rij(ui: &mut egui::Ui, p: crate::stijl::Palet, code: &str, uitleg: &str) {
    ui.label(RichText::new(code).monospace().strong().color(p.accent));
    ui.label(RichText::new(uitleg).color(p.tekst));
    ui.end_row();
}

impl App {
    pub(super) fn docs_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        let host = self.status.as_ref().map(|s| s.hostname.clone()).unwrap_or_else(|| "tak.example.org".into());

        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new(t("Documentatie")).color(p.tekst));
            ui.label(RichText::new(t("Naslagwerk voor CoT, MQTT, Flows, poorten, radio en privacy.")).small().color(p.zacht));
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (pg, naam) in DOC_PAGINAS {
                let actief = self.doc_pagina == pg;
                let btn = egui::Button::new(RichText::new(t(naam)).strong().color(if actief { p.accent } else { p.tekst }))
                    .fill(if actief { p.accent_bg } else { Color32::TRANSPARENT })
                    .corner_radius(egui::CornerRadius::same(7));
                if ui.add(btn).clicked() {
                    self.doc_pagina = pg;
                }
            }
        });
        ui.separator();

        egui::ScrollArea::vertical().id_salt("docs-scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(960.0);
            match self.doc_pagina {
                DocPagina::Start => {
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong(t("Hoe SkirmTAK werkt"));
                        ui.add_space(4.0);
                        ui.label(RichText::new("SkirmTAK bundelt een complete TAK-server (ATAK, iTAK, WinTAK), eigen CA, Mumble-spraak, MQTT-broker, Meshtastic-gateway, PMR446-ontvanger, Flows (Node-RED in Rust) en deze webapp in één statische binary.").color(p.tekst));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.hyperlink_to("skirmtak.com ↗", "https://skirmtak.com");
                            ui.separator();
                            ui.hyperlink_to("Roadmap ↗", "https://roadmap.skirmtak.com");
                            ui.separator();
                            ui.hyperlink_to("GitHub Docs ↗", "https://github.com/phendriksnl/skirmtak/tree/main/docs");
                        });
                    });
                    ui.add_space(8.0);
                    crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                        ui.strong(t("Veelgebruikte schermen"));
                        ui.label(RichText::new("• Overzicht: live KPI-kaartjes, noodmeldingen, weerbericht en Wallboard (tv-stand).\n• Kaart: luchtfoto/BRT/offline MBTiles, clustering, MIL-STD-2525-symbolen, terugkijken + heatmap.\n• Commandopost: chattabbladen (Alle / team / Privé), omroep-sjablonen en alarmen.\n• API: interactieve explorer met live GET-knoppen (▶) voor REST, WS, SSE en MQTT.").color(p.zacht));
                    });
                }
                DocPagina::Cot => {
                    crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                        ui.strong(t("Cursor on Target (CoT) basis"));
                        ui.label(RichText::new("Elk bericht in TAK (positie, marker, chat, alarm, verwijderen) is een CoT-event in XML of protobuf met een `type`-code zoals `a-f-G-U-C-I`.").color(p.zacht));
                        ui.add_space(6.0);
                        egui::Grid::new("doc-cot-grid").striped(true).num_columns(2).show(ui, |ui| {
                            tabel_rij(ui, p, "a-f-… / a-a-…", "Vriend / aangenomen vriend → blauw rechthoekig kader (halve boog bij lucht)");
                            tabel_rij(ui, p, "a-h-… / a-s-…", "Vijand / verdacht → rode ruit");
                            tabel_rij(ui, p, "a-n-…", "Neutraal → groen vierkant");
                            tabel_rij(ui, p, "a-u-… / a-p-…", "Onbekend / in afwachting → gele vierpas");
                            tabel_rij(ui, p, "-U-C-I", "Infanterie → kruis (X) in het kader");
                            tabel_rij(ui, p, "-U-C-R", "Verkenning / recon → schuine streep");
                            tabel_rij(ui, p, "-U-C-A / -E-V", "Pantser / voertuig → ovaal");
                            tabel_rij(ui, p, "-U-C-F", "Vuursteun / mortier → stip in het midden");
                            tabel_rij(ui, p, "-U-S-M / -M-", "Medic / geneeskundig → medisch kruis");
                            tabel_rij(ui, p, "-U-C-H", "HQ / commandopost → vlaggenmast links onderaan");
                            tabel_rij(ui, p, "-A-M-F-Q", "Drone / UAV → vleugelsymbool");
                            tabel_rij(ui, p, "b-t-f", "GeoChat-bericht");
                            tabel_rij(ui, p, "b-a-o-pan / -tbl", "Noodmelding / omroep (Ring The Bell, 911 Alert)");
                            tabel_rij(ui, p, "b-a-o-can", "Noodmelding / omroep annuleren");
                            tabel_rij(ui, p, "t-x-d-d", "Item verwijderen (met <link uid=\"…\">)");
                        });
                    });
                }
                DocPagina::Mqtt => {
                    crate::stijl::kaartje(ui, Some(Color32::from_rgb(0x15, 0x80, 0x7d)), |ui| {
                        ui.strong(format!("MQTT-broker ({host}:8883 TLS)"));
                        ui.label(RichText::new("Ideaal voor ESP32-spelrekwisieten (capture points, bom-props), Home Assistant en Flows. Log in met een beheerdersaccount of een API-token als wachtwoord.").color(p.zacht));
                        ui.add_space(6.0);
                        egui::Grid::new("doc-mqtt-grid").striped(true).num_columns(2).show(ui, |ui| {
                            tabel_rij(ui, p, "<prefix>/position/#", "Live posities van spelers (retained)");
                            tabel_rij(ui, p, "<prefix>/chat", "Binnenkomende GeoChat-berichten");
                            tabel_rij(ui, p, "<prefix>/emergency", "SOS- en omroepmeldingen");
                            tabel_rij(ui, p, "<prefix>/pmr", "PMR446-kanaalactiviteit");
                            tabel_rij(ui, p, "<prefix>/cmd/chat", "Opdracht: stuur chat naar iedereen, groep of callsign");
                            tabel_rij(ui, p, "<prefix>/cmd/marker", "Opdracht: plaats of verplaats een marker");
                            tabel_rij(ui, p, "<prefix>/cmd/emergency", "Opdracht: start of stop omroep/alarm");
                            tabel_rij(ui, p, "<prefix>/cmd/result", "Antwoord/bevestiging van de server");
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new("Voorbeeld: chatbericht sturen via mosquitto_pub").small().color(p.zacht));
                        code_blok(
                            ui,
                            p,
                            &format!(
                                "mosquitto_pub -h {host} -p 8883 --capath /etc/ssl/certs -u <USER> -P <TOKEN> \\\n  -t 'skirmtak/cmd/chat' -m '{{\"to\":\"all\",\"text\":\"Doel Alpha veroverd!\"}}'"
                            ),
                        );
                    });
                }
                DocPagina::Flows => {
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong("Flows (EdgeLink — Node-RED in Rust)");
                        ui.label(RichText::new("Sleep blokjes in het tabblad Flows, druk op Deploy, en het draait direct in de SkirmTAK-server (zonder Node.js of Docker). Alleen voor beheerders.").color(p.zacht));
                        ui.add_space(6.0);
                        ui.label(RichText::new("Voorbeeld-ideeën:\n• 'medic' op MQTT → Shelly-zwaailicht of sirene aan.\n• Elke 15 minuten (inject) → 'Nog 15 min!' via skirmtak/cmd/chat.\n• ESP32 capture point → marker updaten + scorebord bijwerken.\n\nGoed om te weten:\n• Standaardblokjes (inject, function/JS, switch, change, mqtt, http, tcp/udp, file, csv/json/xml) werken.\n• npm-contrib-nodes (node-red-contrib-…) werken niet (EdgeLink is puur Rust).").color(p.tekst));
                    });
                }
                DocPagina::Ingest => {
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong("Aparte ingest & interne routering");
                        ui.label(RichText::new("Externe apparaten (ESP32 capture point, bom-prop, chronograaf, scorebord) praten via HTTP, UDP of TCP met SkirmTAK, dat intern routeert naar Wallboard, MQTT, Chat of CoT.").color(p.zacht));
                        ui.add_space(6.0);
                        egui::Grid::new("doc-ingest-grid").striped(true).num_columns(2).show(ui, |ui| {
                            tabel_rij(ui, p, "GET /api/ingest/vars", "Actuele live variabelen voor Wallboard & Flows");
                            tabel_rij(ui, p, "POST /api/ingest/{key}", "Admin zet één live variabele (body = waarde)");
                            tabel_rij(ui, p, "doel = wallboard", "Live {{sleutel}} op Wallboard & Builder");
                            tabel_rij(ui, p, "doel = mqtt", "Publiceert op <prefix>/ingest/<naam>/<sleutel>");
                            tabel_rij(ui, p, "doel = chat", "Direct als bericht naar GeoChat");
                            tabel_rij(ui, p, "doel = cot", "Ruwe CoT XML direct de Hub-bus op");
                        });
                        ui.add_space(8.0);
                        code_blok(
                            ui,
                            p,
                            &format!("curl -X POST -H 'Authorization: Bearer <TOKEN>' -d '12' https://{host}/api/ingest/score_blauw"),
                        );
                    });
                }
                DocPagina::Iroh => {
                    crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                        ui.strong("P2P & federatie (iroh + iroh-gossip)");
                        ui.label(RichText::new("Drielaags ontwerp: Rootserver (bond/NABV) ↔ Veldserver (organisatie) ↔ Teamservers. Met optionele --features iroh verbinden servers via QUIC + NAT-traversal op basis van hun vaste Node-ID (geen poortforwarding nodig achter 4G/CGNAT).").color(p.zacht));
                        ui.add_space(6.0);
                        egui::Grid::new("doc-iroh-grid").striped(true).num_columns(2).show(ui, |ui| {
                            tabel_rij(ui, p, "GET /api/iroh", "Status, vaste Node-ID (uit data/iroh.key), ALPN en default topic");
                            tabel_rij(ui, p, "iroh (Apache-2.0)", "Puur Rust, past 1-op-1 bij SkirmTAK (MIT OR Apache-2.0)");
                            tabel_rij(ui, p, "Zenoh (Apache-2.0/EPL)", "Ook schoon qua licentie; optioneel i.v.m. binary-grootte");
                            tabel_rij(ui, p, "ZeroTier (MPL/nonfree)", "Gemengde licentie → naast SkirmTAK op OS/router draaien");
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new("De bestaande WebSocket-federatie (wss://) blijft altijd als terugval op netwerken waar UDP/QUIC geblokkeerd is.").small().color(p.zacht));
                    });
                }
                DocPagina::Protocollen => {
                    crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                        ui.strong("Poorten & protocollen");
                        ui.add_space(4.0);
                        egui::Grid::new("doc-ports-grid").striped(true).num_columns(2).show(ui, |ui| {
                            tabel_rij(ui, p, "8080 (HTTP)", "Webapp, REST API, SSE (/api/events), WebSocket (/api/live), Flows (/flows/), offline tegels");
                            tabel_rij(ui, p, "8089 (TCP/TLS)", "CoT-streaming met clientcertificaat (ATAK, iTAK, WinTAK) — XML en TAK Protocol v1 (protobuf)");
                            tabel_rij(ui, p, "8443 (HTTPS/mTLS)", "Marti-API: data packages, uploads, plugin-updateserver");
                            tabel_rij(ui, p, "8446 (HTTPS)", "Certificaat-inschrijving (enrollment via QR/wachtwoord)");
                            tabel_rij(ui, p, "8883 (MQTT/TLS)", "Ingebouwde MQTT-broker met TLS (aan te zetten via [mqtt] listen_tls)");
                            tabel_rij(ui, p, "64738 (TCP/TLS)", "Ingebouwde Mumble-spraakserver (zelfde SkirmTAK-accounts)");
                            tabel_rij(ui, p, "1935 / 8554 / 8189", "Video via MediaMTX (RTMP, RTSP, WebRTC-TCP)");
                        });
                    });
                }
                DocPagina::Radio => {
                    crate::stijl::kaartje(ui, Some(p.groen), |ui| {
                        ui.strong("Spraak (Mumble), PMR446 & LoRa (Meshtastic)");
                        ui.add_space(4.0);
                        ui.label(RichText::new("• Mumble / Mumla: teamkanalen worden automatisch aangemaakt per groep. Inloggen met je SkirmTAK-callsign en wachtwoord.\n• PMR446 via SDR: één goedkope RTL-SDR-stick hoort alle 16 kanalen tegelijk (FM + CTCSS + opnames). Let op de wet: op PMR446 mag je alleen zenden met een typegoedgekeurde PMR446-portofoon (vaste antenne, max. 0,5 W).\n• Meshtastic (LoRa): koppel via USB, TCP of de ingebouwde MQTT-broker. Valt 5G weg in het bos, dan neemt LoRa automatisch over.").color(p.tekst));
                    });
                }
                DocPagina::GastPrivacy => {
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong("Gastaccounts, publieke kaart & evenementregels");
                        ui.add_space(4.0);
                        egui::Grid::new("doc-gast-grid").striped(true).num_columns(2).show(ui, |ui| {
                            tabel_rij(ui, p, "POST /api/gast", "Admin maakt een tijdelijke uitnodigingslink /gast/{code} voor een team");
                            tabel_rij(ui, p, "GET /gast/{code}", "Speler kiest zijn callsign en gaat direct door naar /koppel/{code} (QR + zips)");
                            tabel_rij(ui, p, "GET /api/public/summary", "Privacy-vriendelijke tellingen per team/sector ('<5' of afgerond op 5), nooit callsigns");
                            tabel_rij(ui, p, "GET/PUT /api/evenement/regels", "Koppelregels per team & kant (Rood/Blauw): veiligheid altijd door, geen kruisverkeer");
                        });
                    });
                }
            }
        });
    }
}

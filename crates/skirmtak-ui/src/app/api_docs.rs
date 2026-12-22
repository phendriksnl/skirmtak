//! Tab API: tokenbeheer + interactieve API-documentatie (geïnspireerd op p2000.barfu.nl, MIT).
//!
//! Subsecties: Tokens, Aan de slag, REST, Live (WS/SSE), MQTT, Webhooks en FTS-compat.
//! GET-endpoints hebben een "▶ Voer uit"-knop die het echte antwoord live ophaalt met de huidige sessie.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ApiSectie {
    #[default]
    Tokens,
    Start,
    Rest,
    Live,
    Mqtt,
    Webhooks,
    Fts,
}

const API_SECTIES: [(ApiSectie, &str); 7] = [
    (ApiSectie::Tokens, "Tokens"),
    (ApiSectie::Start, "Aan de slag"),
    (ApiSectie::Rest, "REST"),
    (ApiSectie::Live, "Live (WS/SSE)"),
    (ApiSectie::Mqtt, "MQTT"),
    (ApiSectie::Webhooks, "Webhooks"),
    (ApiSectie::Fts, "FTS-compat"),
];

#[derive(Default)]
pub(super) struct ApiDocsUi {
    pub sectie: ApiSectie,
    pub zoek: String,
    pub bezig: Option<String>,
    pub uitkomst: Option<(String, Result<String, String>)>,
}

fn methode_badge(ui: &mut egui::Ui, m: &str) {
    let bg = match m {
        "GET" => Color32::from_rgb(0x2e, 0x7d, 0x32),
        "POST" => Color32::from_rgb(0xc9, 0x7a, 0x12),
        "PUT" | "PATCH" => Color32::from_rgb(0x1e, 0x6f, 0xb8),
        "DELETE" => Color32::from_rgb(0xc9, 0x3c, 0x37),
        "WS" => Color32::from_rgb(0x6f, 0x42, 0xc1),
        "SSE" => Color32::from_rgb(0x0d, 0x74, 0x90),
        "MQTT" => Color32::from_rgb(0x15, 0x80, 0x7d),
        _ => Color32::from_rgb(0x4d, 0x59, 0x60),
    };
    crate::stijl::badge(ui, m, Color32::WHITE, bg);
}

fn code_blok(ui: &mut egui::Ui, _p: crate::stijl::Palet, code: &str) {
    let trimmed = code.trim_start();
    let lang = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        fastframe_ui_editor::Language::Json
    } else if trimmed.starts_with("curl ") || trimmed.starts_with("export ") || trimmed.starts_with('#') {
        fastframe_ui_editor::Language::Shell
    } else if trimmed.starts_with('[') && trimmed.contains('=') {
        fastframe_ui_editor::Language::Toml
    } else {
        fastframe_ui_editor::Language::Plain
    };
    let rows = code.lines().count().clamp(1, 14);
    let mut buf = code.to_string();
    ui.vertical(|ui| {
        fastframe_ui_editor::CodeEditor::new(&mut buf)
            .id_salt(("api-code", code.len(), code.lines().next().unwrap_or("")))
            .language(lang)
            .find_labels(crate::stijl::editor_find_labels())
            .readonly(true)
            .line_numbers(rows > 2)
            .rows(rows)
            .max_height(260.0)
            .show(ui);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(fastframe_ui::Button::ghost(format!("{} {}", egui_phosphor::regular::COPY, t("Kopiëren"))).small()).clicked() {
                    ui.ctx().copy_text(code.to_string());
                }
            });
        });
    });
}

fn endpoint_rij(ui: &mut egui::Ui, p: crate::stijl::Palet, methode: &str, pad: &str, uitleg: &str, draai: &mut Option<String>, kan_draaien: bool) {
    ui.horizontal_wrapped(|ui| {
        methode_badge(ui, methode);
        ui.label(RichText::new(pad).monospace().strong().color(p.tekst));
        ui.label(RichText::new(uitleg).color(p.zacht));
        if kan_draaien && ui.small_button("▶").on_hover_text(t("Live uitvoeren")).clicked() {
            *draai = Some(pad.to_string());
        }
    });
    ui.add_space(3.0);
}

impl App {
    pub(super) fn api_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        let b = self.net.basis.clone();
        let ws = b.replacen("http", "ws", 1);
        let host = self.status.as_ref().map(|s| s.hostname.clone()).unwrap_or_else(|| "tak.example.org".into());
        let sectie_lbl = API_SECTIES.iter().find(|(s, _)| *s == self.api_docs.sectie).map(|(_, n)| t(n)).unwrap_or("Start");
        if let Some(level) = crate::stijl::breadcrumb(ui, "bc-api", &[t("Veld"), "API-explorer", sectie_lbl]) {
            if level == 0 {
                self.v.tab = Tab::Overzicht;
                self.ververs(Tab::Overzicht);
            } else if level == 1 {
                self.api_docs.sectie = ApiSectie::Start;
            }
        }

        ui.horizontal_wrapped(|ui| {
            crate::stijl::pagina_kop(
                ui,
                egui_phosphor::regular::CODE,
                "API-explorer",
                Some(t("REST · WebSocket · SSE · MQTT (TLS 8883) · Webhooks · Authorization: Bearer <token>")),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(format!("{} {}", egui_phosphor::regular::COPY, &b)).on_hover_text(t("Basis-URL kopiëren")).clicked() {
                    ui.ctx().copy_text(b.clone());
                }
                if self.api_docs.sectie == ApiSectie::Rest {
                    ui.add(egui::TextEdit::singleline(&mut self.api_docs.zoek).desired_width(190.0).hint_text(t("Filter endpoints…")));
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (s, naam) in API_SECTIES {
                let actief = self.api_docs.sectie == s;
                let btn = egui::Button::new(RichText::new(t(naam)).strong().color(if actief { p.accent } else { p.tekst }))
                    .fill(if actief { p.accent_bg } else { Color32::TRANSPARENT })
                    .corner_radius(egui::CornerRadius::same(7));
                if ui.add(btn).clicked() {
                    self.api_docs.sectie = s;
                }
            }
        });
        ui.separator();

        let mut draai: Option<String> = None;
        let mut weg: Option<String> = None;
        let mut maak_token = false;
        let mut kopieer_toast: Option<&'static str> = None;

        egui::ScrollArea::vertical().id_salt("api-docs-scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(960.0);
            match self.api_docs.sectie {
                ApiSectie::Tokens => {
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong(t("API-tokens"));
                        ui.label(RichText::new(t("Voor koppelingen (Node-RED, scripts, FreeTAKServer-compatibele REST-API): header Authorization: Bearer <token>.")).small().color(p.zacht));
                        ui.add_space(6.0);
                        if self.tokens.is_empty() {
                            ui.label(RichText::new(t("Nog geen tokens aangemaakt.")).color(p.zacht));
                        } else {
                            for tok in &self.tokens {
                                ui.horizontal(|ui| {
                                    crate::stijl::stip(ui, p.groen, 3.5);
                                    ui.label(RichText::new(&tok.name).strong());
                                    ui.label(RichText::new(datum(&tok.created)).small().color(p.zacht));
                                    if ui.small_button("🗑").clicked() {
                                        weg = Some(tok.name.clone());
                                    }
                                });
                            }
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.nieuw_token.0).hint_text(t("naam, bijv. node-red")).desired_width(220.0));
                            if ui.add_enabled(!self.nieuw_token.0.trim().is_empty(), egui::Button::new(t("➕ Token maken"))).clicked() {
                                maak_token = true;
                            }
                        });
                        if let Some(tok) = self.nieuw_token.1.clone() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(t("Nieuw token (alleen nu zichtbaar):")).strong().color(p.geel));
                            code_blok(ui, p, &tok);
                        }
                    });
                }
                ApiSectie::Start => {
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong(t("Snel proberen"));
                        ui.label(RichText::new(t("Klik op ▶ om een GET-endpoint live met je huidige sessie op te halen. Voor scripts en koppelingen gebruik je een Bearer-token uit het tabblad Tokens.")).color(p.zacht));
                        ui.add_space(6.0);
                        endpoint_rij(ui, p, "GET", "/api/status", t("serverstatus, versie, poorten, velden"), &mut draai, true);
                        endpoint_rij(ui, p, "GET", "/api/events/recent", t("laatste gestructureerde events"), &mut draai, true);
                        ui.add_space(6.0);
                        code_blok(ui, p, &format!("curl -H 'Authorization: Bearer <TOKEN>' {b}/api/status"));
                    });
                }
                ApiSectie::Rest => {
                    crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                        ui.strong(t("Uitlezen (GET)"));
                        ui.add_space(4.0);
                        for (pad, descr) in [
                            ("/api/status", "serverstatus, versie, velden"),
                            ("/api/clients", "open CoT-verbindingen"),
                            ("/api/euds", "bekende apparaten en laatst gezien"),
                            ("/api/users", "spelers, rollen en groepen"),
                            ("/api/mesh", "Meshtastic-gateways en nodes"),
                            ("/api/mumble", "Mumble-kanalen en gebruikers"),
                            ("/api/pmr/status", "PMR446-ontvanger en kanalen"),
                            ("/api/kaartpakketten", "beschikbare veldkits"),
                            ("/api/events/recent", "recente events (chat, SOS, posities)"),
                            ("/metrics", "Prometheus-metrics"),
                        ] {
                            endpoint_rij(ui, p, "GET", pad, t(descr), &mut draai, pad != "/metrics");
                        }
                    });
                    ui.add_space(8.0);
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong(t("Aansturen (POST / PUT / DELETE)"));
                        ui.add_space(4.0);
                        for (m, pad, descr) in [
                            ("POST", "/api/chat", "bericht naar iedereen, groep of callsign"),
                            ("POST", "/api/marker", "marker of aanwijzer (SPI) plaatsen"),
                            ("POST", "/api/emergency", "omroep/noodmelding starten of stoppen"),
                            ("POST", "/api/delete", "marker of item op uid verwijderen"),
                            ("POST", "/api/cot", "ruwe CoT XML injecteren"),
                            ("POST", "/api/mesh/send", "tekstbericht naar LoRa-mesh"),
                            ("GET", "/api/track/{uid}", "positiegeschiedenis (replay/GPX)"),
                        ] {
                            endpoint_rij(ui, p, m, pad, t(descr), &mut draai, false);
                        }
                        ui.add_space(6.0);
                        code_blok(
                            ui,
                            p,
                            &format!(
                                "curl -H 'Authorization: Bearer <TOKEN>' -H 'Content-Type: application/json' \\\n  -d '{{\"to\":\"group\",\"group\":\"Blauw\",\"text\":\"naar het doel\"}}' {b}/api/chat"
                            ),
                        );
                    });
                    ui.add_space(8.0);
                    let q = self.api_docs.zoek.trim().to_lowercase();
                    let groepen: &[(&str, Color32, &[(&str, &str, &str, bool)])] = &[
                        (
                            "Live Queries & Publiek",
                            p.groen,
                            &[
                                ("GET", "/api/live/queries", "dichtstbijzijnde spelers bij SOS, >5 min stilstand & rollen", true),
                                ("GET", "/api/public/summary", "privacy-veilige aantallen per team/sector (<5)", true),
                                ("GET", "/publiek", "publieke HTML-overzichtspagina", false),
                            ],
                        ),
                        (
                            "Spelers, Profielen & Aanvragen",
                            p.accent,
                            &[
                                ("GET", "/api/me/profiel", "eigen spelerprofiel (avatar, bio, replica)", true),
                                ("PUT", "/api/me/profiel", "eigen spelerprofiel opslaan", false),
                                ("GET", "/api/spelerprofielen", "alle spelerprofielen", true),
                                ("GET", "/speler/{username}", "publieke HTML-spelerkaart (ook voor ATAK)", false),
                                ("POST", "/api/aanvraag", "publieke account-aanvraag insturen", false),
                                ("GET", "/api/aanvragen", "admin: openstaande aanvragen", true),
                                ("POST", "/api/aanvragen/{id}/goedkeuren", "admin: aanvraag omzetten in account", false),
                            ],
                        ),
                        (
                            "Spraak (Mumble), Bestanden & Rollen",
                            p.blauw,
                            &[
                                ("POST", "/api/mumble/move", "admin: speler naar ander spraakkanaal verplaatsen", false),
                                ("POST", "/api/mumble/mute", "admin: speler muten/deafen", false),
                                ("POST", "/api/mumble/kick", "admin: speler uit spraak kicken", false),
                                ("GET", "/api/files/{hash}/zip", "inhoudslijst van een .zip-bestand (spawn_blocking)", false),
                                ("POST", "/api/evenement/verbinden", "admin: veldserver koppelen via code of adres", false),
                                ("GET", "/api/rollen", "rechtenmatrix per rol (6 rollen)", true),
                                ("PUT", "/api/rollen/{rol}", "admin: rechten voor één rol opslaan", false),
                                ("GET", "/api/ingest/vars", "alle live ingest / Wallboard-variabelen", true),
                                ("GET", "/api/scripts", "Rhai-status, limieten & geplande hooks", true),
                            ],
                        ),
                    ];
                    for (titel, kleur, items) in groepen {
                        let gefilterd: Vec<_> = items
                            .iter()
                            .filter(|(m, pad, descr, _)| {
                                q.is_empty()
                                    || m.to_lowercase().contains(&q)
                                    || pad.to_lowercase().contains(&q)
                                    || descr.to_lowercase().contains(&q)
                            })
                            .collect();
                        if gefilterd.is_empty() {
                            continue;
                        }
                        crate::stijl::kaartje(ui, Some(*kleur), |ui| {
                            ui.strong(t(titel));
                            ui.add_space(4.0);
                            for (m, pad, descr, kan_get) in gefilterd {
                                endpoint_rij(ui, p, m, pad, t(descr), &mut draai, *kan_get);
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
                ApiSectie::Live => {
                    crate::stijl::kaartje(ui, Some(Color32::from_rgb(0x6f, 0x42, 0xc1)), |ui| {
                        ui.horizontal(|ui| {
                            methode_badge(ui, "WS");
                            ui.strong(format!("{ws}/api/live"));
                        });
                        ui.label(RichText::new(t("Realtime WebSocket-stroom (CoT, verbindingen, PMR). Gebruikt je sessiecookie of ?token=…")).color(p.zacht));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            methode_badge(ui, "WS");
                            ui.label(RichText::new(format!("{ws}/api/public/live")).monospace().strong());
                        });
                        ui.label(RichText::new(t("Vertraagde openbare stroom (zonder login, als public_view aan staat).")).color(p.zacht));
                    });
                    ui.add_space(8.0);
                    crate::stijl::kaartje(ui, Some(Color32::from_rgb(0x0d, 0x74, 0x90)), |ui| {
                        ui.horizontal(|ui| {
                            methode_badge(ui, "SSE");
                            ui.strong(format!("{b}/api/events"));
                        });
                        ui.label(RichText::new(t("Server-Sent Events: ideaal voor Node-RED, Home Assistant, curl en dashboards.")).color(p.zacht));
                        ui.add_space(6.0);
                        code_blok(ui, p, &format!("curl -N -H 'Authorization: Bearer <TOKEN>' {b}/api/events"));
                    });
                }
                ApiSectie::Mqtt => {
                    crate::stijl::kaartje(ui, Some(Color32::from_rgb(0x15, 0x80, 0x7d)), |ui| {
                        ui.horizontal(|ui| {
                            methode_badge(ui, "MQTT");
                            ui.strong(format!("{host}:8883 (TLS)"));
                        });
                        ui.label(RichText::new(t("Ingebouwde broker. Log in met een SkirmTAK-account of een API-token als wachtwoord. Zet [mqtt] listen_tls aan voor TLS-poort 8883.")).color(p.zacht));
                        ui.add_space(6.0);
                        for (topic, descr) in [
                            ("<prefix>/position/#", "live posities van spelers (retained)"),
                            ("<prefix>/chat", "GeoChat-berichten"),
                            ("<prefix>/emergency", "noodmeldingen en omroepen"),
                            ("<prefix>/pmr", "PMR446-kanaalactiviteit"),
                            ("<prefix>/cmd/chat", "opdracht: chat sturen"),
                            ("<prefix>/cmd/marker", "opdracht: marker plaatsen"),
                            ("<prefix>/cmd/emergency", "opdracht: omroep starten/stoppen"),
                            ("<prefix>/cmd/result", "antwoord op een opdracht"),
                        ] {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(topic).monospace().strong().color(p.accent));
                                ui.label(RichText::new(t(descr)).color(p.zacht));
                            });
                        }
                        ui.add_space(6.0);
                        code_blok(ui, p, &format!("mosquitto_sub -h {host} -p 8883 --capath /etc/ssl/certs -u <USER> -P <TOKEN> -t '#' -v"));
                    });
                }
                ApiSectie::Webhooks => {
                    crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                        ui.strong(t("Uitgaande webhooks (HMAC-SHA256)"));
                        ui.label(RichText::new(t("Configureer webhooks onder Instellingen → Koppelingen. Elke POST bevat header X-Skirmtak-Signature: sha256=<hex> waarmee je ontvanger de echtheid controleert.")).color(p.zacht));
                        ui.add_space(6.0);
                        ui.label(RichText::new(t("Beschikbare events: chat, emergency, position, marker, drawing, delete, connected, disconnected, pmr, cot.")).monospace().small().color(p.tekst));
                        ui.add_space(6.0);
                        code_blok(
                            ui,
                            p,
                            "mac = hmac.new(secret.encode(), raw_body, hashlib.sha256).hexdigest()\nassert hmac.compare_digest(header, f\"sha256={mac}\")",
                        );
                    });
                }
                ApiSectie::Fts => {
                    crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                        ui.strong(t("FreeTAKServer-compatibele routes"));
                        ui.label(RichText::new(t("Bestaande scripts voor FreeTAKServer werken vaak direct met hetzelfde Bearer-token.")).color(p.zacht));
                        ui.add_space(4.0);
                        for (m, pad, descr) in [
                            ("POST", "/ManageChat/postChatToAll", "bericht naar iedereen"),
                            ("POST", "/ManageGeoObject/postGeoObject", "marker plaatsen"),
                            ("POST", "/ManageEmergency/postEmergency", "noodmelding versturen"),
                            ("GET", "/ManageEmergency/getEmergency", "actieve noodmeldingen ophalen"),
                            ("DELETE", "/ManageEmergency/deleteEmergency", "noodmelding stoppen"),
                            ("POST", "/ManagePresence/postPresence", "aanwezigheid melden"),
                        ] {
                            endpoint_rij(ui, p, m, pad, t(descr), &mut draai, m == "GET");
                        }
                        ui.add_space(6.0);
                        code_blok(ui, p, &format!("curl -H 'Authorization: Bearer <TOKEN>' -d '{{\"message\":\"cease fire\"}}' {b}/ManageChat/postChatToAll"));
                    });
                }
            }

            if let Some(url) = &self.api_docs.bezig {
                ui.add_space(10.0);
                ui.label(RichText::new(format!("{} {url} …", t("Laden:"))).color(p.zacht));
            }
            if let Some((url, res)) = self.api_docs.uitkomst.clone() {
                ui.add_space(10.0);
                crate::stijl::kaartje(ui, Some(if res.is_ok() { p.groen } else { p.rood }), |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(t("Antwoord"));
                        ui.label(RichText::new(&url).small().monospace().color(p.zacht));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Ok(txt) = &res {
                                if ui.small_button("📋").on_hover_text(t("Kopiëren")).clicked() {
                                    ui.ctx().copy_text(txt.clone());
                                    kopieer_toast = Some("antwoord gekopieerd");
                                }
                            }
                            if ui.small_button("×").clicked() {
                                self.api_docs.uitkomst = None;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    match res {
                        Ok(body) => {
                            let mooi = serde_json::from_str::<serde_json::Value>(&body)
                                .ok()
                                .and_then(|v| serde_json::to_string_pretty(&v).ok())
                                .unwrap_or(body);
                            let kort = if mooi.len() > 4000 { format!("{}…", &mooi[..4000]) } else { mooi };
                            egui::ScrollArea::vertical().id_salt("api-resp").max_height(260.0).show(ui, |ui| {
                                ui.add(egui::Label::new(RichText::new(kort).monospace().size(12.0).color(p.tekst)).wrap());
                            });
                        }
                        Err(e) => {
                            ui.label(RichText::new(e).color(p.rood));
                        }
                    }
                });
            }
        });

        if let Some(txt) = kopieer_toast {
            self.melden(t(txt), false, ui.ctx());
        }
        if let Some(n) = weg {
            self.actie("DELETE", &format!("/api/tokens/{n}"), None, t("token verwijderd"), Some(Tab::Api));
        }
        if maak_token {
            self.net.post("/api/tokens", serde_json::json!({"name": self.nieuw_token.0.trim()}), Msg::NewToken);
            self.nieuw_token.0.clear();
        }
        if let Some(pad) = draai {
            self.api_docs.bezig = Some(pad.clone());
            self.api_docs.uitkomst = None;
            let p2 = pad.clone();
            self.net.get(&pad, move |r: Res<serde_json::Value>| Msg::ApiProbe(p2, r));
        }
    }
}

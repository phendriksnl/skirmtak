//! Opt-in GeoChat assistant. Consume commands before history, MQTT and federation.
use crate::{cot, hub::Hub, veldkit::Kaarten, App};
use serde_json::json;
use std::{
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

const HELP: &str = "Red Queen + status, veld Lutjebroek, veld Lelystad, info, kaart, afstand, markeer, bevestig, annuleer of vraag …";
const BB: &str = "blood-bounds-lutjebroek";
const BA: &str = "balls-and-arrows-lelystad";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    users: Vec<String>,
    provider: Option<String>,
    model: Option<String>,
    api_key: Option<String>,
    bloodbounds_hash: Option<String>,
    ballsandarrows_hash: Option<String>,
}

#[derive(Default)]
pub struct Session {
    enabled: bool,
    config: Option<Config>,
    field: Option<&'static str>,
    position: Option<(Instant, f64, f64)>,
    pending: Option<(Instant, f64, f64)>,
    last_request: Option<Instant>,
}

fn command(text: &str) -> Option<&str> {
    let text = text.trim();
    for prefix in ["!rq", "red queen", "redqueen"] {
        if text.get(..prefix.len()).is_some_and(|s| s.eq_ignore_ascii_case(prefix)) {
            let rest = &text[prefix.len()..];
            if rest.starts_with(|c: char| c.is_alphanumeric()) {
                return None;
            }
            return Some(rest.trim_start_matches(|c: char| c.is_whitespace() || ",:.".contains(c)));
        }
    }
    None
}

fn reply(hub: &Hub, id: u64, text: &str) {
    let clean: String = text.chars().filter(|c| !c.is_control() || *c == '\n').take(900).collect();
    hub.send_to(
        id,
        cot::chat("SKIRMTAK-RQ", "RedQueen", "All Chat Rooms", "All Chat Rooms", &clean).into(),
    );
}

fn safe_zone(kaarten: &Kaarten, slug: &str) -> Option<(f64, f64)> {
    let geo = kaarten.objecten(slug)?;
    let f = geo["features"].as_array()?.iter().find(|f| {
        f["geometry"]["type"] == "Point"
            && f["properties"]["soort"] == "safezone"
            && f["properties"]["naam"]
                .as_str()
                .is_some_and(|s| s.to_lowercase().starts_with("safe zone"))
    })?;
    let xy = &f["geometry"]["coordinates"];
    Some((xy[1].as_f64()?, xy[0].as_f64()?))
}

impl Session {
    pub fn new(dir: &Path, transport: &str, user: Option<&str>) -> Self {
        let path = dir.join("redqueen.toml");
        if !path.exists() {
            return Self::default();
        }
        let config = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str::<Config>(&s).ok())
            .filter(|c| transport == "tls" && c.users.iter().any(|u| Some(u.as_str()) == user));
        Self {
            enabled: true,
            config,
            ..Self::default()
        }
    }

    pub fn handle(&mut self, app: &App, id: u64, ev: &cot::Event) -> bool {
        if !self.enabled {
            return false;
        }
        if ev.chat.is_none() {
            if self.config.is_some() && ev.is_sa() {
                self.position =
                    (ev.lat.abs() <= 90. && ev.lon.abs() <= 180. && (ev.lat != 0. || ev.lon != 0.)).then(|| (Instant::now(), ev.lat, ev.lon));
            }
            return false;
        }
        let Some(cmd) = command(&ev.remarks) else { return false };
        let Some(config) = &self.config else {
            reply(&app.hub, id, "RedQueen is niet beschikbaar voor deze verbinding.");
            return true;
        };
        let lower = cmd.trim_end_matches(['.', '?', '!']).trim().to_lowercase();
        if lower == "kaart" {
            let hash = match self.field {
                Some(BB) => &config.bloodbounds_hash,
                Some(BA) => &config.ballsandarrows_hash,
                _ => {
                    reply(&app.hub, id, "Kies eerst een veld: Red Queen veld Lutjebroek of Red Queen veld Lelystad.");
                    return true;
                }
            };
            if let Some(f) = hash.as_deref().and_then(|h| app.db.file(h)).filter(|f| f.tool == "public") {
                let port = app.cfg.listen.marti.rsplit(':').next().unwrap_or("8443");
                let url = format!("https://{}:{port}/Marti/sync/content?hash={}", app.cfg.hostname, f.hash);
                app.hub.send_to(
                    id,
                    cot::fileshare(crate::web::HQ_UID, "HQ", &f.name, &url, &f.hash, f.size as usize).into(),
                );
                reply(&app.hub, id, &format!("Aangeboden: {}", f.name));
            } else {
                reply(&app.hub, id, "Geen kaartpakket gekoppeld voor dit veld.");
            }
        } else if lower.starts_with("vraag ") {
            let Some((url, model, key)) = endpoint(config) else {
                reply(&app.hub, id, "Geen AI-model gekoppeld. Lokale opdrachten: Red Queen help.");
                return true;
            };
            if cmd.len() > 1500 || self.last_request.is_some_and(|t| t.elapsed().as_secs() < 15) {
                reply(&app.hub, id, "Maximaal 1500 bytes en één modelvraag per 15 seconden.");
                return true;
            }
            self.last_request = Some(Instant::now());
            let hub = app.hub.clone();
            let question = cmd.split_once(' ').map_or("", |(_, q)| q.trim()).to_owned();
            tokio::task::spawn_blocking(move || {
                let answer = ask(url, &model, &key, &question);
                reply(&hub, id, answer.as_deref().unwrap_or("Model niet bereikbaar of geen geldig antwoord."));
            });
        } else {
            let answer = self.local(&app.kaarten, &lower, |xml| app.hub.send_to(id, xml.into()));
            reply(&app.hub, id, &answer);
        }
        true
    }

    fn local(&mut self, maps: &Kaarten, cmd: &str, send: impl FnOnce(String)) -> String {
        match cmd {
            "status" => {
                let field = self.field.and_then(|s| maps.kit(s)).map_or("geen", |k| &k.naam);
                let model = self.config.as_ref().and_then(endpoint).map_or("uit".into(), |(_, m, _)| m);
                return format!("RedQueen online. Veld: {field}. AI: {model}.");
            }
            "annuleer" => {
                self.pending = None;
                return "Markering geannuleerd.".into();
            }
            "bevestig" => {
                let Some((t, lat, lon)) = self.pending.take() else {
                    return "Geen markering in afwachting.".into();
                };
                if t.elapsed().as_secs() >= 60 {
                    return "Bevestiging verlopen.".into();
                }
                send(cot::marker(
                    &uuid::Uuid::new_v4().to_string(),
                    "b-m-p-s-m",
                    "RQ Safe Zone",
                    lat,
                    lon,
                    "Indicatieve veldkitpositie",
                    3600,
                ));
                return "Safe Zone naar deze verbinding gestuurd.".into();
            }
            "veld blood bounds" | "veld bloodbounds" | "blood bounds" | "veld lutjebroek" => self.field = Some(BB),
            "veld balls en arrows" | "veld balls & arrows" | "veld balls and arrows" | "veld lelystad" => self.field = Some(BA),
            "info" | "afstand" | "afstand tot de safe zone" | "markeer" | "markeer safe zone" | "safe zone" => (),
            _ => return HELP.into(),
        }
        self.pending = None;
        let Some(slug) = self.field else {
            return "Kies eerst: Red Queen veld Lutjebroek of Red Queen veld Lelystad.".into();
        };
        let Some(kit) = maps.kit(slug) else { return "Veldkit ontbreekt.".into() };
        if cmd == "info" || cmd.starts_with("veld ") || cmd == "blood bounds" {
            return format!("{} · {}. Veldkit (controleer briefing): {}", kit.naam, kit.plaats, kit.info);
        }
        let Some((lat, lon)) = safe_zone(maps, slug) else {
            return "Safe Zone onbekend.".into();
        };
        if cmd.starts_with("markeer") {
            self.pending = Some((Instant::now(), lat, lon));
            return format!(
                "Safe Zone {} ({lat:.6}, {lon:.6}) op je eigen kaart? Binnen 60 s: Red Queen bevestig.",
                kit.naam
            );
        }
        if cmd.starts_with("afstand") {
            let Some((_, a, b)) = self.position.filter(|(t, _, _)| t.elapsed().as_secs() < 120) else {
                return "Geen recente positie ontvangen. Controleer gps en positiedeling.".into();
            };
            return format!(
                "Safe Zone {}: circa {:.0} m hemelsbreed, indicatief.",
                kit.naam,
                crate::cot::haversine_m(a, b, lat, lon)
            );
        }
        format!("Safe Zone {}: {lat:.6}, {lon:.6} (indicatief).", kit.naam)
    }
}

fn endpoint(c: &Config) -> Option<(&'static str, String, String)> {
    let url = match c.provider.as_deref()? {
        "openai" => "https://api.openai.com/v1/chat/completions",
        "gemini" => "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        "openrouter" => "https://openrouter.ai/api/v1/chat/completions",
        _ => return None,
    };
    Some((
        url,
        c.model.clone().filter(|v| !v.is_empty())?,
        c.api_key.clone().filter(|v| !v.is_empty())?,
    ))
}

fn ask(url: &str, model: &str, key: &str, question: &str) -> Option<String> {
    let body = json!({"model":model, "messages":[
        {"role":"system","content":"Antwoord kort in het Nederlands. Je hebt geen toegang tot GPS, veldgegevens of acties."},
        {"role":"user","content":question}
    ]});
    let mut req = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(25))
        .build()
        .post(url)
        .set("Authorization", &format!("Bearer {key}"))
        .set("Content-Type", "application/json");
    if url.starts_with("https://openrouter.ai/") {
        req = req.set("X-Title", "SkirmTAK RedQueen");
    }
    let response = req.send_string(&body.to_string()).ok()?;
    let value: serde_json::Value = serde_json::from_reader(response.into_reader().take(131072)).ok()?;
    value["choices"][0]["message"]["content"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefix() {
        assert_eq!(command("Red Queen, afstand."), Some("afstand."));
        assert_eq!(command("!rq help"), Some("help"));
        assert_eq!(command("red queens"), None);
        assert_eq!(command("gewone chat"), None);
    }
    #[test]
    fn tls_only() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        assert!(!Session::new(&dir, "tls", Some("test")).enabled);
        std::fs::write(dir.join("redqueen.toml"), "users = ['test']").unwrap();
        assert!(Session::new(&dir, "tls", Some("test")).config.is_some());
        assert!(Session::new(&dir, "tls", Some("other")).config.is_none());
        assert!(Session::new(&dir, "tcp", Some("test")).config.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn providers() {
        let cfg = |p: &str, m: &str, k: &str| Config {
            users: vec![],
            provider: Some(p.into()),
            model: Some(m.into()),
            api_key: Some(k.into()),
            bloodbounds_hash: None,
            ballsandarrows_hash: None,
        };
        assert_eq!(
            endpoint(&cfg("openrouter", "google/gemini-3.8-flash", "k")).map(|(u, m, _)| (u, m)),
            Some(("https://openrouter.ai/api/v1/chat/completions", "google/gemini-3.8-flash".into()))
        );
        assert_eq!(
            endpoint(&cfg("gemini", "g", "k")).map(|(u, _, _)| u),
            Some("https://generativelanguage.googleapis.com/v1beta/openai/chat/completions")
        );
        assert_eq!(
            endpoint(&cfg("openai", "o", "k")).map(|(u, _, _)| u),
            Some("https://api.openai.com/v1/chat/completions")
        );
        assert!(endpoint(&cfg("unknown", "m", "k")).is_none());
        assert!(endpoint(&cfg("openrouter", "", "k")).is_none());
        assert!(endpoint(&cfg("openrouter", "m", "")).is_none());
    }
    #[test]
    fn local_commands() {
        let maps = Kaarten::new(Path::new("/nonexistent"), false);
        let mut s = Session::default();
        let no = |_| panic!("unexpected marker");
        assert!(s.local(&maps, "veld lutjebroek", no).contains("Blood Bounds"));
        assert!(s.local(&maps, "afstand", no).contains("gps"));
        s.local(&maps, "markeer", no);
        s.local(&maps, "veld lelystad", no);
        s.local(&maps, "bevestig", no);
        s.position = Some((Instant::now(), 52.529503, 5.528446));
        assert!(s.local(&maps, "afstand", no).contains(" 0 m"));
        s.local(&maps, "markeer", no);
        let mut sent = false;
        s.local(&maps, "bevestig", |x| sent = cot::Event::parse(&x).unwrap().lat == 52.529503);
        assert!(sent);
        s.local(&maps, "bevestig", no);
    }
}

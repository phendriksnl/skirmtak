//! HTTP naar de server: elk verzoek levert later één `Msg` op in de inbox van de app.

use serde::de::DeserializeOwned;
use crate::i18n::tf;
use std::sync::mpsc::Sender;

pub struct Net<M> {
    pub basis: String,
    pub token: Option<String>,
    tx: Sender<M>,
    ctx: egui::Context,
}

pub type Res<T> = Result<T, String>;

impl<M: Send + 'static> Net<M> {
    pub fn new(basis: String, tx: Sender<M>, ctx: egui::Context) -> Self {
        Net { basis, token: None, tx, ctx }
    }

    /// Zelf berichten in de inbox zetten (bijv. na het inlezen van een bestand).
    pub fn inbox(&self) -> (Sender<M>, egui::Context) {
        (self.tx.clone(), self.ctx.clone())
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.basis)
    }

    /// URL met `?token=` voor downloads en WebSockets.
    pub fn url_token(&self, path: &str) -> String {
        match &self.token {
            Some(t) => format!("{}{path}{}token={t}", self.basis, if path.contains('?') { '&' } else { '?' }),
            None => self.url(path),
        }
    }

    pub fn ws_url(&self, path: &str) -> String {
        self.url_token(path).replacen("http", "ws", 1)
    }

    fn send<T: DeserializeOwned + 'static>(&self, method: ehttp::Method, path: &str, body: Option<serde_json::Value>, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        let body = body.map(|b| (serde_json::to_vec(&b).unwrap_or_default(), "application/json"));
        self.send_ruw(method, path, body, f)
    }

    /// POST met een ruwe body (bijv. een APK).
    pub fn post_bytes<T: DeserializeOwned + 'static>(&self, path: &str, body: Vec<u8>, mime: &'static str, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        self.send_ruw(ehttp::Method::POST, path, Some((body, mime)), f)
    }

    fn send_ruw<T: DeserializeOwned + 'static>(&self, method: ehttp::Method, path: &str, body: Option<(Vec<u8>, &'static str)>, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        let url = self.url(path);
        let mut req = match body {
            Some((b, mime)) => {
                let mut r = ehttp::Request::post(url, b);
                r.headers.insert("Content-Type", mime);
                r
            }
            None => {
                let mut r = ehttp::Request::get(url);
                r.headers.insert("Content-Type", "application/json");
                r
            }
        };
        req.method = method;
        if let Some(t) = &self.token {
            req.headers.insert("Authorization", format!("Bearer {t}"));
        }
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(req, move |r| {
            let r: Res<T> = match r {
                Ok(r) if r.ok => {
                    let text = r.text().unwrap_or_default();
                    serde_json::from_str(if text.is_empty() { "null" } else { text }).map_err(|e| tf("antwoord onleesbaar: {}", &[&e]))
                }
                Ok(r) => {
                    let text = r.text().unwrap_or_default().to_string();
                    let msg = serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                        .unwrap_or(text);
                    Err(format!("{} {msg}", r.status))
                }
                Err(e) => Err(e),
            };
            let _ = tx.send(f(r));
            ctx.request_repaint();
        });
    }

    pub fn get<T: DeserializeOwned + 'static>(&self, path: &str, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        self.send(ehttp::Method::GET, path, None, f)
    }
    pub fn post<T: DeserializeOwned + 'static>(&self, path: &str, body: impl serde::Serialize, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        self.send(ehttp::Method::POST, path, serde_json::to_value(body).ok(), f)
    }
    pub fn put<T: DeserializeOwned + 'static>(&self, path: &str, body: impl serde::Serialize, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        self.send(ehttp::Method::PUT, path, serde_json::to_value(body).ok(), f)
    }
    pub fn patch<T: DeserializeOwned + 'static>(&self, path: &str, body: impl serde::Serialize, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        self.send(ehttp::Method::PATCH, path, serde_json::to_value(body).ok(), f)
    }
    pub fn delete<T: DeserializeOwned + 'static>(&self, path: &str, f: impl FnOnce(Res<T>) -> M + Send + 'static) {
        self.send(ehttp::Method::DELETE, path, None, f)
    }
}

//! Eigen positie van de (veld)server uit gpsd: een GPS-muis of de GNSS van een modem op de Flipper One/
//! Raspberry Pi. De server staat dan als eenheid op de kaart van iedereen (commandopost, mast, basis).
//!
//! gpsd-protocol: `?WATCH={"enable":true,"json":true}`, daarna JSON-regels; `TPV` met `mode` ≥ 2 heeft een fix.

use crate::App;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

pub const UID_PREFIX: &str = "SKIRMTAK-GPS-";

/// Positie uit een gpsd-regel (lat, lon, hae, snelheid m/s, koers).
pub fn tpv(regel: &str) -> Option<(f64, f64, f64, Option<f64>, Option<f64>)> {
    let v: serde_json::Value = serde_json::from_str(regel).ok()?;
    if v["class"] != "TPV" || v["mode"].as_i64().unwrap_or(0) < 2 {
        return None;
    }
    let (la, lo) = (v["lat"].as_f64()?, v["lon"].as_f64()?);
    let hae = v["altHAE"].as_f64().or(v["alt"].as_f64()).unwrap_or(9_999_999.0);
    Some((la, lo, hae, v["speed"].as_f64(), v["track"].as_f64()))
}

fn afstand_m(la1: f64, lo1: f64, la2: f64, lo2: f64) -> f64 {
    let x = (lo2 - lo1).to_radians() * ((la1 + la2) / 2.0).to_radians().cos();
    let y = (la2 - la1).to_radians();
    (x * x + y * y).sqrt() * 6_371_000.0
}

pub async fn run(app: Arc<App>) {
    let g = app.cfg.gpsd.clone();
    let uid = format!("{UID_PREFIX}{}", app.cfg.hostname);
    let callsign = if g.callsign.is_empty() { app.cfg.hostname.clone() } else { g.callsign.clone() };
    loop {
        match TcpStream::connect(&g.adres).await {
            Ok(mut s) => {
                tracing::info!("gpsd connected at {}", g.adres);
                if s.write_all(b"?WATCH={\"enable\":true,\"json\":true}\n").await.is_err() {
                    continue;
                }
                let mut regels = BufReader::new(s).lines();
                let mut laatst: Option<(Instant, f64, f64)> = None;
                while let Ok(Ok(Some(r))) = tokio::time::timeout(Duration::from_secs(60), regels.next_line()).await {
                    let Some((la, lo, hae, speed, koers)) = tpv(&r) else { continue };
                    // elke interval_s, of eerder als we meer dan 25 m verplaatst zijn
                    let verplaatst = laatst.is_some_and(|(_, a, b)| afstand_m(a, b, la, lo) > 25.0);
                    if laatst.is_some_and(|(t, ..)| t.elapsed() < Duration::from_secs(g.interval_s.max(5) as u64)) && !verplaatst {
                        continue;
                    }
                    laatst = Some((Instant::now(), la, lo));
                    let track = match (speed, koers) {
                        (Some(s), Some(k)) => format!(r#"<track speed="{s:.1}" course="{k:.0}"/>"#),
                        _ => String::new(),
                    };
                    let detail = format!(
                        r#"<contact callsign="{}"/><precisionlocation geopointsrc="GPS" altsrc="GPS"/>{track}<remarks>skirmtak-server (gpsd)</remarks>"#,
                        crate::cot::esc(&callsign)
                    );
                    let mut xml = crate::cot::event(&uid, &g.cot_type, "m-g", la, lo, (g.interval_s as i64 * 3).max(120), &detail);
                    if hae < 9_000_000.0 {
                        xml = xml.replacen(r#"hae="0""#, &format!(r#"hae="{hae:.1}""#), 1);
                    }
                    crate::web::send(&app, xml, &skirmtak_api::Target::All, "gpsd");
                }
                tracing::warn!("gpsd: connection lost or no data, retrying in 10 s");
            }
            Err(e) => tracing::debug!("gpsd {}: {e}", g.adres),
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tpv_regels() {
        assert_eq!(super::tpv(r#"{"class":"TPV","mode":1}"#), None, "geen fix");
        assert_eq!(super::tpv(r#"{"class":"SKY","mode":3}"#), None);
        let p = super::tpv(r#"{"class":"TPV","device":"/dev/ttyACM0","mode":3,"lat":52.5281,"lon":5.5282,"altHAE":1.5,"speed":0.3,"track":90.0}"#).unwrap();
        assert_eq!(p, (52.5281, 5.5282, 1.5, Some(0.3), Some(90.0)));
    }
}

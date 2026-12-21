//! Airsoftvelden in Nederland (onderzoek in `kaarten/`, punten via PDOK, veldgrenzen uit OSM / ODbL).
//! Ingebakken als keuzelijst voor de wizard en als kaartlaag.

use skirmtak_api::Field;

pub struct Veld {
    pub naam: String,
    pub plaats: String,
    pub status: String,
    pub website: String,
    pub lat: f64,
    pub lon: f64,
    /// Veldgrens [lon, lat] als OSM die heeft.
    pub vlak: Vec<[f64; 2]>,
}

const GEOJSON: &str = include_str!("../../../kaarten/velden.geojson");

pub fn laden() -> Vec<Veld> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(GEOJSON) else { return vec![] };
    let s = |p: &serde_json::Value, k: &str| p.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
    let mut punten: Vec<Veld> = vec![];
    let mut vlakken: Vec<(String, Vec<[f64; 2]>)> = vec![];
    for f in v["features"].as_array().into_iter().flatten() {
        let p = &f["properties"];
        let g = &f["geometry"];
        match g["type"].as_str() {
            Some("Point") => {
                let c = &g["coordinates"];
                let (Some(lon), Some(lat)) = (c[0].as_f64(), c[1].as_f64()) else { continue };
                punten.push(Veld {
                    naam: s(p, "naam"),
                    plaats: s(p, "plaats"),
                    status: s(p, "status"),
                    website: s(p, "website"),
                    lat,
                    lon,
                    vlak: vec![],
                });
            }
            Some("Polygon") => {
                let ring: Vec<[f64; 2]> = g["coordinates"][0]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| Some([c[0].as_f64()?, c[1].as_f64()?]))
                    .collect();
                // alleen veldgrenzen van het airsoftveld zelf, niet van paintball ernaast
                let naam = s(p, "naam").to_lowercase();
                if naam.contains("paintball") && !naam.contains("airsoft") {
                    continue;
                }
                vlakken.push((s(p, "veld"), ring));
            }
            _ => {}
        }
    }
    // vlak bij het veld met dezelfde naam, anders het dichtstbijzijnde punt (binnen ~2 km)
    for (veld, ring) in vlakken {
        if ring.is_empty() {
            continue;
        }
        if let Some(v) = punten.iter_mut().find(|v| v.naam == veld && v.vlak.is_empty()) {
            v.vlak = ring;
            continue;
        }
        let (cx, cy) = ring.iter().fold((0.0, 0.0), |a, c| (a.0 + c[0], a.1 + c[1]));
        let (cx, cy) = (cx / ring.len() as f64, cy / ring.len() as f64);
        if let Some(v) = punten
            .iter_mut()
            .filter(|v| v.vlak.is_empty())
            .min_by(|a, b| ((a.lon - cx).hypot(a.lat - cy)).total_cmp(&(b.lon - cx).hypot(b.lat - cy)))
            .filter(|v| (v.lon - cx).hypot(v.lat - cy) < 0.02)
        {
            v.vlak = ring;
        }
    }
    punten.sort_by(|a, b| a.naam.cmp(&b.naam));
    punten
}

impl Veld {
    pub fn field(&self) -> Field {
        Field { name: format!("{}, {}", self.naam, self.plaats), lat: self.lat, lon: self.lon, zoom: 16.5 }
    }
    pub fn actief(&self) -> bool {
        !self.status.contains("gesloten")
    }
}

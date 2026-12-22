//! SurrealDB PoC voor SkirmTAK: grafen (`RELATE`) en live queries (`LIVE SELECT`).
//!
//! Licentie-noot: SurrealDB gebruikt BSL 1.1 (geen open source). Daarom staat deze proef
//! in een aparte workspace onder `experiments/surrealdb-poc/`.
//!
//! Draaien: `cd experiments/surrealdb-poc && cargo run`

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use surrealdb::engine::local::Mem;
use surrealdb::Surreal;

#[derive(Debug, Serialize, Deserialize)]
struct Positie {
    callsign: String,
    team: String,
    lat: f64,
    lon: f64,
}

#[tokio::main]
async fn main() -> surrealdb::Result<()> {
    let db = Surreal::new::<Mem>(()).await?;
    db.use_ns("skirmtak").use_db("demo").await?;

    // 1. Grafen: team -> member_of -> speler -> attended -> event -> played_at -> veld
    db.query(
        r#"
        CREATE team:blauw SET name = 'Blauw';
        CREATE team:rood  SET name = 'Rood';
        CREATE speler:viper SET callsign = 'viper', role = 'Team Lead';
        CREATE speler:wolf  SET callsign = 'wolf',  role = 'Medic';
        CREATE veld:lelystad SET name = 'Balls & Arrows, Lelystad';
        CREATE event:skirm_dec SET title = 'Zondagskirm';

        RELATE speler:viper->member_of->team:blauw;
        RELATE speler:wolf->member_of->team:rood;
        RELATE speler:viper->attended->event:skirm_dec;
        RELATE speler:wolf->attended->event:skirm_dec;
        RELATE event:skirm_dec->played_at->veld:lelystad;
        "#,
    )
    .await?;

    // Eén graafquery: wie doet mee aan dit event en in welk team?
    let mut resp = db
        .query("SELECT callsign, ->member_of->team.name AS teams FROM speler WHERE ->attended->event CONTAINS event:skirm_dec;")
        .await?;
    let deelnemers: Vec<serde_json::Value> = resp.take(0)?;
    println!("Deelnemers (graafquery): {deelnemers:?}");

    // 2. Live Query: ontvang elke positie-update realtime zonder eigen broadcast-bus
    let mut stream = db.select("position").live().await?;
    let _p: Option<Positie> = db
        .create(("position", "viper"))
        .content(Positie { callsign: "viper".into(), team: "Blauw".into(), lat: 52.52905, lon: 5.52870 })
        .await?;

    if let Some(Ok(update)) = stream.next().await {
        println!("Live query update: {:?}", update);
    }

    Ok(())
}

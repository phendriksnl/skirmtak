//! Deellink voor WhatsApp: `/prik/<code>` (datumprikker + bevestigde skirms) en `/prik/<code>/<id>` (één skirm).
//!
//! Zonder inloggen: wie de link heeft tikt op zijn naam (onthouden in de browser) en kiest met grote knoppen.
//! De link is geheim (16 tekens); een beheerder kan hem vervangen, dan werkt de oude niet meer.
//! WhatsApp toont een voorbeeld met titel en datums (OpenGraph).

use crate::team;
use crate::web::{bad, err};
use crate::App;
use axum::extract::{Path, RawQuery, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use skirmtak_api::i18n::{vertaal, vertaalf};
use skirmtak_api::{RijderVraag, Skirm, StemVraag, TeamOverzicht};
use rand::Rng;
use rusqlite::OptionalExtension;
use std::sync::Arc;

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS team_meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);";

fn nieuwe_code() -> String {
    const T: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut r = rand::thread_rng();
    (0..16).map(|_| T[r.gen_range(0..T.len())] as char).collect()
}

/// De geheime code van de deellink (wordt de eerste keer gemaakt).
pub fn code(app: &App) -> String {
    let c = app.db.met(|c| c.query_row("SELECT v FROM team_meta WHERE k = 'deellink'", [], |r| r.get::<_, String>(0)).optional()).ok().flatten();
    c.unwrap_or_else(|| vernieuw(app))
}

pub fn vernieuw(app: &App) -> String {
    let c = nieuwe_code();
    let _ = app.db.met(|db| db.execute("INSERT INTO team_meta (k, v) VALUES ('deellink', ?1) ON CONFLICT(k) DO UPDATE SET v = ?1", [&c]));
    c
}

fn geldig(app: &App, c: &str) -> bool {
    !c.is_empty() && code(app) == c
}

/// Deellink; het webadres wordt onthouden voor berichten zonder verzoek (herinnering).
pub fn url(app: &App, headers: &HeaderMap) -> String {
    let basis = crate::web::web_basis(app, headers);
    let _ = app.db.met(|c| c.execute("INSERT INTO team_meta (k, v) VALUES ('basis', ?1) ON CONFLICT(k) DO UPDATE SET v = ?1", [&basis]));
    format!("{basis}/prik/{}", code(app))
}

/// Deellink met het laatst bekende webadres (of de hostnaam).
pub fn url_onthouden(app: &App) -> String {
    let basis = app.db.met(|c| c.query_row("SELECT v FROM team_meta WHERE k = 'basis'", [], |r| r.get::<_, String>(0)).optional()).ok().flatten();
    format!("{}/prik/{}", basis.unwrap_or_else(|| format!("https://{}", app.cfg.hostname)), code(app))
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/prik/{code}", get(pagina))
        .route("/prik/{code}/data", get(data))
        .route("/prik/{code}/stem", post(stem))
        .route("/prik/{code}/rijder", post(rijder))
        .route("/prik/{code}/{id}", get(pagina_skirm))
}

/// Wat de deelpagina toont: prikker en bevestigde/afgelaste skirms, en de teamleden.
fn overzicht(app: &App) -> TeamOverzicht {
    let mut o = team::overzicht(app);
    o.skirms.retain(|s| matches!(s.status.as_str(), "kandidaat" | "bevestigd" | "afgelast"));
    o.bronnen.clear();
    o
}

async fn data(State(app): State<Arc<App>>, Path(c): Path<String>) -> Response {
    if !geldig(&app, &c) {
        return err(StatusCode::NOT_FOUND, "deze link werkt niet meer");
    }
    Json(overzicht(&app)).into_response()
}

#[derive(serde::Deserialize)]
struct Wie<T> {
    naam: String,
    skirm: i64,
    #[serde(flatten)]
    v: T,
}

fn lid(app: &App, naam: &str) -> bool {
    app.db.user(naam).is_some_and(|u| u.active && !u.is_viewer())
}

async fn stem(State(app): State<Arc<App>>, Path(c): Path<String>, Json(w): Json<Wie<StemVraag>>) -> Response {
    if !geldig(&app, &c) {
        return err(StatusCode::NOT_FOUND, "deze link werkt niet meer");
    }
    if !lid(&app, &w.naam) {
        return bad("onbekende naam");
    }
    tracing::info!("share link: {} answers for skirm {}: {:?} {:?}", w.naam, w.skirm, w.v.beschikbaar, w.v.aanmelding);
    match team::stem_opslaan(&app, w.skirm, &w.naam, &w.v) {
        Ok(()) => Json(overzicht(&app)).into_response(),
        Err(r) => r,
    }
}

async fn rijder(State(app): State<Arc<App>>, Path(c): Path<String>, Json(w): Json<Wie<RijderVraag>>) -> Response {
    if !geldig(&app, &c) {
        return err(StatusCode::NOT_FOUND, "deze link werkt niet meer");
    }
    if !lid(&app, &w.naam) {
        return bad("onbekende naam");
    }
    match team::rijder_opslaan(&app, w.skirm, &w.naam, &w.v) {
        Ok(()) => Json(overzicht(&app)).into_response(),
        Err(r) => r,
    }
}

const DAGEN: [&str; 7] = ["ma", "di", "wo", "do", "vr", "za", "zo"];
const DAGEN_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// "za 9-1 10:00" (voor WhatsApp-voorbeeld en berichten); Engels "Sat 9-1 10:00".
pub fn kort_wanneer(s: &Skirm, en: bool) -> String {
    use chrono::Datelike;
    let Some(d) = s.start.get(..10).and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else { return s.start.clone() };
    let dagen = if en { DAGEN_EN } else { DAGEN };
    let mut t = format!("{} {}-{}", dagen[d.weekday().num_days_from_monday() as usize], d.day(), d.month());
    if let Some(tijd) = s.start.get(11..16) {
        t += &format!(" {tijd}");
    }
    t
}

pub fn veld_kort(s: &Skirm) -> &str {
    s.locatie.split(',').next().unwrap_or(&s.locatie)
}

async fn pagina(State(app): State<Arc<App>>, headers: HeaderMap, RawQuery(q): RawQuery, Path(c): Path<String>) -> Response {
    let en = crate::web::taal_engels(app.cfg.en(), &headers, q.as_deref());
    toon(&app, &headers, en, &c, None)
}

async fn pagina_skirm(State(app): State<Arc<App>>, headers: HeaderMap, RawQuery(q): RawQuery, Path((c, id)): Path<(String, i64)>) -> Response {
    let en = crate::web::taal_engels(app.cfg.en(), &headers, q.as_deref());
    toon(&app, &headers, en, &c, Some(id))
}

/// Teksten voor het script van de pagina (als JSON-object `T`).
fn teksten(en: bool) -> serde_json::Value {
    let fouten: serde_json::Map<String, serde_json::Value> = [
        ("deze link werkt niet meer", vertaal(en, "deze link werkt niet meer")),
        ("onbekende naam", vertaal(en, "onbekende naam")),
        ("onbekende skirm", vertaal(en, "onbekende skirm")),
        ("onbekende keuze", vertaal(en, "onbekende keuze")),
        ("onbekend antwoord", vertaal(en, "onbekend antwoord")),
        ("je kunt niet met jezelf meerijden", vertaal(en, "je kunt niet met jezelf meerijden")),
        ("maximaal 8 plekken", vertaal(en, "maximaal 8 plekken")),
    ]
    .into_iter()
    .map(|(nl, vertaald)| (nl.to_string(), serde_json::Value::from(vertaald)))
    .collect();
    let dagen: Vec<&str> = if en { vec!["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] } else { vec!["zo", "ma", "di", "wo", "do", "vr", "za"] };
    let mut t: serde_json::Map<String, serde_json::Value> = [
        ("voorkeur", vertaal(en, "voorkeur")),
        ("kan", vertaal(en, "kan")),
        ("misschien", vertaal(en, "misschien")),
        ("kanNiet", vertaal(en, "kan niet")),
        ("ikGa", vertaal(en, "✅ ik ga")),
        ("aanmMisschien", vertaal(en, "❔ misschien")),
        ("ikGaNiet", vertaal(en, "❌ ik ga niet")),
        ("verlopen", vertaal(en, "Deze link werkt niet meer. Vraag in de groep om de nieuwe link.")),
        ("mislukt", vertaal(en, "mislukt")),
        ("geenVerbinding", vertaal(en, "geen verbinding")),
        ("wie", vertaal(en, "Wie ben jij?")),
        ("tikNaam", vertaal(en, "Tik op je naam. Je telefoon onthoudt het.")),
        ("hoi", vertaal(en, "Hoi ")),
        ("nietJij", vertaal(en, "niet jij?")),
        ("bevestigd", vertaal(en, "Bevestigd")),
        ("wanneer", vertaal(en, "Wanneer kun jij?")),
        ("geenDatums", vertaal(en, "Er staan nu geen datums in de prikker.")),
        ("ookInApp", vertaal(en, "Ook in de app: ")),
        ("naarTeam", vertaal(en, " → 📅 Team")),
        ("opgeslagen", vertaal(en, "opgeslagen")),
        ("website", vertaal(en, "↗ website van het veld")),
        ("afgelast", vertaal(en, "🚫 AFGELAST")),
        ("betaald", vertaal(en, "ingeschreven en betaald bij het veld")),
        ("inschrijven", vertaal(en, "↗ inschrijven bij het veld")),
        ("route", vertaal(en, "🧭 route")),
        ("gaan", vertaal(en, "✅ gaan")),
        ("rMisschien", vertaal(en, "❔ misschien")),
        ("niet", vertaal(en, "❌ niet")),
        ("nogNiet", vertaal(en, "· nog niet")),
        ("carpool", vertaal(en, "🚗 Carpool")),
        ("niemandRijdt", vertaal(en, "Nog niemand rijdt.")),
        ("plek1", vertaal(en, "{} plek")),
        ("plekN", vertaal(en, "{} plekken")),
        ("vrijHaakjes", vertaal(en, "({} vrij)")),
        ("mee", vertaal(en, "mee: ")),
        ("nietMeerMee", vertaal(en, "je rijdt niet meer mee")),
        ("uitstappen", vertaal(en, "uitstappen")),
        ("meeMet", vertaal(en, "je rijdt mee met {}")),
        ("meerijden", vertaal(en, "🙋 meerijden")),
        ("nVrij", vertaal(en, "{} vrij")),
        ("vertrek", vertaal(en, "vertrek, bijv. Hoorn 8:30")),
        ("autoOpgeslagen", vertaal(en, "auto opgeslagen")),
        ("opslaan", vertaal(en, "💾 opslaan")),
        ("rijdtNietMeer", vertaal(en, "je rijdt niet meer")),
        ("ikRijdNiet", vertaal(en, "ik rijd niet")),
        ("annuleren", vertaal(en, "annuleren")),
        ("autoAanpassen", vertaal(en, "✏ mijn auto aanpassen")),
        ("ikRijd", vertaal(en, "🚗 ik rijd")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), serde_json::Value::from(v)))
    .collect();
    t.insert("fouten".into(), fouten.into());
    t.insert("dagen".into(), dagen.into());
    t.insert("komma".into(), (if en { "." } else { "," }).into());
    t.into()
}

/// De pagina met taal en teksten ingevuld (JSON in een script: `</` onschadelijk maken).
fn vul_pagina(en: bool) -> String {
    let t = teksten(en).to_string().replace("</", "<\\/");
    PAGINA.replace("{{lang}}", if en { "en" } else { "nl" }).replace("{{teksten}}", &t)
}

fn toon(app: &App, headers: &HeaderMap, en: bool, c: &str, focus: Option<i64>) -> Response {
    if !geldig(app, c) {
        let melding = format!(
            "<div id=\"app\"><h1>{}</h1><p>{}</p></div>",
            vertaal(en, "Deze link werkt niet meer"),
            vertaal(en, "Vraag in de groep om de nieuwe link, of open de app.")
        );
        return (
            StatusCode::NOT_FOUND,
            Html(
                vul_pagina(en)
                    .replace("{{titel}}", vertaal(en, "Link verlopen"))
                    .replace("{{beschrijving}}", "")
                    .replace("{{url}}", "")
                    .replace("{{code}}", "")
                    .replace("{{focus}}", "null")
                    .replace("<div id=\"app\"></div>", &melding),
            ),
        )
            .into_response();
    }
    let o = overzicht(app);
    let (titel, beschrijving) = match focus.and_then(|id| o.skirms.iter().find(|s| s.id == id)) {
        Some(s) => {
            let gaan = s.stemmen.iter().filter(|x| x.aanmelding.as_deref() == Some("ja")).count();
            let kop = match s.status.as_str() {
                "bevestigd" => "✅",
                "afgelast" => vertaal(en, "🚫 Afgelast:"),
                _ => "🗳",
            };
            (
                format!("{kop} {} · {} @ {}", kort_wanneer(s, en), s.titel, veld_kort(s)),
                if s.status == "kandidaat" {
                    vertaal(en, "Kun jij? Tik op je naam en kies.").to_string()
                } else {
                    vertaalf(en, "{} gaan. Tik op je naam: aanmelden en carpool.", &[&gaan])
                },
            )
        }
        None => {
            let datums: Vec<String> = o.skirms.iter().filter(|s| s.status == "kandidaat").take(6).map(|s| format!("{} {}", kort_wanneer(s, en), veld_kort(s))).collect();
            let vast: Vec<String> = o.skirms.iter().filter(|s| s.status == "bevestigd").take(2).map(|s| format!("✅ {} {}", kort_wanneer(s, en), veld_kort(s))).collect();
            let mut b = vast.join(" · ");
            if !datums.is_empty() {
                if !b.is_empty() {
                    b += " — ";
                }
                b += &vertaalf(en, "Wanneer kun jij? {}", &[&datums.join(" · ")]);
            }
            (
                vertaal(en, "SkirmTAK · skirms prikken").to_string(),
                if b.is_empty() { vertaal(en, "Tik op je naam en kies.").into() } else { b },
            )
        }
    };
    let e = crate::cot::esc;
    let url = format!("{}/prik/{c}{}", crate::web::web_basis(app, headers), focus.map(|i| format!("/{i}")).unwrap_or_default());
    (
        [(header::CACHE_CONTROL, "no-store")],
        Html(
            vul_pagina(en)
                .replace("{{titel}}", &e(&titel))
                .replace("{{beschrijving}}", &e(&beschrijving))
                .replace("{{url}}", &e(&url))
                .replace("{{code}}", c)
                .replace("{{focus}}", &focus.map(|i| i.to_string()).unwrap_or("null".into())),
        ),
    )
        .into_response()
}

const PAGINA: &str = r##"<!doctype html><html lang="{{lang}}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><meta name="robots" content="noindex">
<title>{{titel}}</title>
<meta property="og:title" content="{{titel}}"><meta property="og:description" content="{{beschrijving}}">
<meta property="og:url" content="{{url}}"><meta property="og:type" content="website"><meta property="og:site_name" content="SkirmTAK">
<meta name="theme-color" content="#16181c">
<style>
*{box-sizing:border-box} body{font-family:system-ui,-apple-system,sans-serif;background:#16181c;color:#e6e6e6;margin:0;padding:12px;max-width:640px;margin:auto;line-height:1.4;-webkit-tap-highlight-color:transparent}
h1{font-size:1.3em;margin:6px 0 2px} h2{font-size:1.05em;margin:22px 0 8px;color:#9aa0a8;text-transform:uppercase;letter-spacing:.05em}
.logo{font-weight:800;letter-spacing:.06em}.logo b{color:#e0563b}
.kaart{background:#22252b;border-radius:12px;padding:12px 14px;margin:10px 0}.kaart.focus{outline:2px solid #2f6fde}
.wanneer{font-weight:700;font-size:1.1em}.waar,.zwak{color:#9aa0a8;font-size:.92em}.vol{color:#ff6b5b}
.knoppen{display:grid;grid-template-columns:repeat(4,1fr);gap:6px;margin:10px 0 6px}.knoppen.drie{grid-template-columns:repeat(3,1fr)}
button{font:inherit;color:#e6e6e6;background:#30343b;border:0;border-radius:10px;padding:11px 6px;cursor:pointer}
button.aan{background:#2f6fde;color:#fff;font-weight:700} button.klein{padding:7px 10px;font-size:.9em} button:disabled{opacity:.5}
.namen{display:grid;grid-template-columns:repeat(2,1fr);gap:8px;margin:12px 0}.namen button{padding:16px;font-size:1.1em;font-weight:600}
.chips span{display:inline-block;background:#2b2f36;border-radius:12px;padding:2px 9px;margin:2px 3px 2px 0;font-size:.88em}
.chips span.ik{outline:1px solid #2f6fde}
.rij{display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin:6px 0} a{color:#7fb4ff}
input,select{font:inherit;background:#16181c;color:#e6e6e6;border:1px solid #3a3e46;border-radius:8px;padding:8px}
label.vink{display:flex;gap:8px;align-items:center;margin:8px 0} label.vink input{width:22px;height:22px}
#melding{position:fixed;left:12px;right:12px;bottom:12px;background:#2f6fde;color:#fff;padding:12px;border-radius:10px;display:none;text-align:center}
#melding.fout{background:#c0392b}
</style></head><body>
<div class="logo">PEW<b>PATROL</b></div>
<div id="app"></div><div id="melding"></div>
<script>
const CODE="{{code}}", FOCUS={{focus}}, T={{teksten}};
function fm(s,...a){let i=0;return s.replace(/\{\}/g,()=>a[i++])}
const BESCH=[["voorkeur","⭐",T.voorkeur],["kan","✅",T.kan],["misschien","❔",T.misschien],["nee","❌",T.kanNiet]];
const AANM=[["ja",T.ikGa],["misschien",T.aanmMisschien],["nee",T.ikGaNiet]];
const DAG=T.dagen;
let D=null, naam=localStorage.getItem("pp_naam"), rijdenOpen=null;
function h(t,a,...k){const e=document.createElement(t);for(const[n,v]of Object.entries(a||{})){if(n==="on")for(const[ev,f]of Object.entries(v))e.addEventListener(ev,f);else if(n==="class")e.className=v;else if(v!==false&&v!=null)e.setAttribute(n,v===true?"":v)}for(const c of k.flat())if(c!=null&&c!==false)e.append(c instanceof Node?c:document.createTextNode(c));return e}
function wanneer(s){const d=new Date(s.start.slice(0,10)+"T12:00");let t=DAG[d.getDay()]+" "+d.getDate()+"-"+(d.getMonth()+1);if(s.start.length>10){t+=" "+s.start.slice(11,16);if(s.eind&&s.eind.length>10)t+="–"+s.eind.slice(11,16)}return t}
function prijs(s){return s.prijs!=null?"€"+s.prijs.toFixed(2).replace(".",T.komma):""}
function melding(t,fout){const m=document.getElementById("melding");m.textContent=t;m.className=fout?"fout":"";m.style.display="block";clearTimeout(m._t);m._t=setTimeout(()=>m.style.display="none",fout?5000:1800)}
async function laad(){const r=await fetch("/prik/"+CODE+"/data");if(!r.ok){document.getElementById("app").textContent=T.verlopen;return}D=await r.json();teken()}
async function stuur(pad,body,ok){try{const r=await fetch("/prik/"+CODE+"/"+pad,{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify(Object.assign({naam},body))});const j=await r.json();if(!r.ok){melding(T.fouten[j.error]||j.error||T.mislukt,true);return}D=j;teken();if(ok)melding(ok)}catch(e){melding(T.geenVerbinding,true)}}
function kies(n){naam=n;localStorage.setItem("pp_naam",n);teken();window.scrollTo(0,0)}
function teken(){
 const app=document.getElementById("app");app.textContent="";
 if(!naam||!D.leden.includes(naam)){
  app.append(h("h1",{},T.wie),h("p",{class:"zwak"},T.tikNaam),
   h("div",{class:"namen"},D.leden.map(l=>h("button",{on:{click:()=>kies(l)}},l))));return}
 app.append(h("div",{class:"rij"},h("span",{},T.hoi,h("b",{},naam)),h("button",{class:"klein",on:{click:()=>{localStorage.removeItem("pp_naam");naam=null;teken()}}},T.nietJij)));
 let lijst=D.skirms.slice();if(FOCUS!=null)lijst.sort((a,b)=>(b.id===FOCUS)-(a.id===FOCUS));
 const vast=lijst.filter(s=>s.status!=="kandidaat"), prik=lijst.filter(s=>s.status==="kandidaat");
 if(vast.length){app.append(h("h2",{},T.bevestigd));vast.forEach(s=>app.append(bevestigd(s)))}
 app.append(h("h2",{},T.wanneer));
 if(!prik.length)app.append(h("p",{class:"zwak"},T.geenDatums));
 prik.forEach(s=>app.append(kandidaat(s)));
 app.append(h("p",{class:"zwak",style:"margin-top:24px"},T.ookInApp,h("a",{href:"/"},location.host),T.naarTeam));
 if(FOCUS!=null&&!teken.gescrold){teken.gescrold=1;const f=document.getElementById("s"+FOCUS);if(f)f.scrollIntoView({block:"center"})}
}
function kop(s){return [h("div",{class:"wanneer"},wanneer(s)+"  ·  "+s.titel),h("div",{class:"waar"},s.locatie,prijs(s)?"  ·  "+prijs(s):"",s.plekken?h("span",{class:s.plekken==="vol"?"vol":""},"  ·  "+s.plekken):""),s.notitie?h("div",{class:"zwak"},s.notitie):""]}
function mijn(s){return s.stemmen.find(x=>x.username===naam)||{}}
function kandidaat(s){
 const m=mijn(s);
 return h("div",{class:"kaart"+(s.id===FOCUS?" focus":""),id:"s"+s.id},kop(s),
  h("div",{class:"knoppen"},BESCH.map(([k,i,t])=>h("button",{class:m.beschikbaar===k?"aan":"",on:{click:()=>stuur("stem",{skirm:s.id,beschikbaar:k},T.opgeslagen)}},i+" "+t))),
  h("div",{class:"chips"},s.stemmen.filter(x=>x.beschikbaar).map(x=>h("span",{class:x.username===naam?"ik":""},(BESCH.find(b=>b[0]===x.beschikbaar)||["","·"])[1]+" "+x.username)),
   D.leden.filter(l=>!s.stemmen.some(x=>x.username===l&&x.beschikbaar)).map(l=>h("span",{class:"zwak"},"· "+l))),
  s.url?h("div",{class:"rij"},h("a",{href:s.url,target:"_blank",rel:"noopener"},T.website)):"")}
function bevestigd(s){
 const m=mijn(s), af=s.status==="afgelast";
 const groep=(k)=>s.stemmen.filter(x=>x.aanmelding===k).map(x=>x.username+(x.ingeschreven?" ✔":""));
 const nog=D.leden.filter(l=>!s.stemmen.some(x=>x.username===l&&x.aanmelding));
 const k=h("div",{class:"kaart"+(s.id===FOCUS?" focus":""),id:"s"+s.id},af?h("div",{class:"vol"},h("b",{},T.afgelast)):"",kop(s));
 if(!af){
  k.append(h("div",{class:"knoppen drie"},AANM.map(([a,t])=>h("button",{class:m.aanmelding===a?"aan":"",on:{click:()=>stuur("stem",{skirm:s.id,aanmelding:a},T.opgeslagen)}},t))));
  const v=h("input",{type:"checkbox",checked:!!m.ingeschreven,on:{change:e=>stuur("stem",{skirm:s.id,ingeschreven:e.target.checked},T.opgeslagen)}});
  k.append(h("label",{class:"vink"},v,T.betaald));
  k.append(h("div",{class:"rij"},s.url?h("a",{href:s.url,target:"_blank",rel:"noopener"},T.inschrijven):"",s.lat!=null?h("a",{href:"https://www.google.com/maps/dir/?api=1&destination="+s.lat.toFixed(5)+","+s.lon.toFixed(5),target:"_blank",rel:"noopener"},T.route):""));
 }
 const regels=[[T.gaan,groep("ja")],[T.rMisschien,groep("misschien")],[T.niet,groep("nee")],[T.nogNiet,nog]];
 regels.forEach(([t,v])=>{if(v.length)k.append(h("div",{class:"zwak"},h("b",{},t+" ("+v.length+"): "),v.join(", ")))});
 if(af)return k;
 k.append(h("div",{style:"margin-top:10px;font-weight:700"},T.carpool));
 if(!s.rijders.length)k.append(h("div",{class:"zwak"},T.niemandRijdt));
 const ikRijd=s.rijders.some(r=>r.username===naam);
 s.rijders.forEach(r=>{
  const mee=s.stemmen.filter(x=>x.rijdt_mee===r.username).map(x=>x.username), vrij=Math.max(0,r.plekken-mee.length);
  const rij=h("div",{class:"rij"},h("b",{},r.username),h("span",{class:"zwak"},fm(r.plekken===1?T.plek1:T.plekN,r.plekken)+" "+fm(T.vrijHaakjes,vrij)+(r.vertrek?" · "+r.vertrek:"")+(mee.length?" · "+T.mee+mee.join(", "):"")));
  if(r.username!==naam){
   if(m.rijdt_mee===r.username)rij.append(h("button",{class:"klein",on:{click:()=>stuur("stem",{skirm:s.id,rijdt_mee:""},T.nietMeerMee)}},T.uitstappen));
   else if(vrij>0&&!ikRijd)rij.append(h("button",{class:"klein",on:{click:()=>stuur("stem",{skirm:s.id,rijdt_mee:r.username,aanmelding:"ja"},fm(T.meeMet,r.username))}},T.meerijden));
  }
  k.append(rij)});
 const eigen=s.rijders.find(r=>r.username===naam);
 if(rijdenOpen===s.id){
  const p=h("select",{},[1,2,3,4,5,6,7].map(n=>h("option",{value:n,selected:(eigen?eigen.plekken:3)===n},fm(T.nVrij,n))));
  const vt=h("input",{placeholder:T.vertrek,value:eigen?eigen.vertrek:"",style:"flex:1;min-width:160px"});
  k.append(h("div",{class:"rij"},p,vt),h("div",{class:"rij"},
   h("button",{class:"aan",on:{click:()=>{rijdenOpen=null;stuur("rijder",{skirm:s.id,plekken:+p.value,vertrek:vt.value},T.autoOpgeslagen)}}},T.opslaan),
   eigen?h("button",{on:{click:()=>{rijdenOpen=null;stuur("rijder",{skirm:s.id,plekken:0,vertrek:""},T.rijdtNietMeer)}}},T.ikRijdNiet):"",
   h("button",{on:{click:()=>{rijdenOpen=null;teken()}}},T.annuleren)));
 } else k.append(h("div",{class:"rij"},h("button",{class:"klein",on:{click:()=>{rijdenOpen=s.id;teken()}}},eigen?T.autoAanpassen:T.ikRijd)));
 return k}
laad();
</script></body></html>"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagina_tweetalig() {
        let en = vul_pagina(true);
        assert!(en.contains(r#"<html lang="en">"#) && en.contains("Who are you?") && en.contains("\"komma\":\".\""));
        assert!(en.contains("\"deze link werkt niet meer\":\"this link no longer works\""));
        let nl = vul_pagina(false);
        assert!(nl.contains(r#"<html lang="nl">"#) && nl.contains("Wie ben jij?"));
    }
}

//! skirmtak-ui — webapp (egui → WebAssembly) van SkirmTAK, ingebakken in de server.
//!
//! - installatiewizard bij de eerste start (servernaam, beheerder, opties, spelers in één keer)
//! - kaart (PDOK luchtfoto/BRT) met spelers, markers, noodmeldingen en de NL-airsoftvelden
//! - beheer: verbindingen, spelers (QR/verbindingspakket), certificaten (intrekken), bestanden, API-tokens
//! - commandopost: chat, markers, omroep
//! - PMR446: activiteit per kanaal, live meeluisteren, opnames
//! - instellingen: alles uit `skirmtak.toml`, met opslaan en herstarten

mod app;
mod audio;
mod i18n;
mod kaart;
mod net;
mod qr;
mod stijl;
mod velden;
mod wizard;

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    console_error_panic_hook::set_once();
    eframe::WebLogger::init(log::LevelFilter::Info).ok();

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().and_then(|w| w.document()).expect("geen document");
        let canvas = document
            .get_element_by_id("pp")
            .expect("canvas #pp ontbreekt")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("#pp is geen canvas");
        let res = eframe::WebRunner::new()
            .start(canvas, eframe::WebOptions::default(), Box::new(|cc| Ok(Box::new(app::App::new(cc, None)))))
            .await;
        if let Some(el) = document.get_element_by_id("laden") {
            match res {
                Ok(()) => el.remove(),
                Err(e) => el.set_inner_html(&format!("<p>{}</p>", i18n::tf("Starten mislukt: {}", &[&format!("{e:?}")]))),
            }
        }
    });
}

/// Native, om te ontwikkelen: `cargo run -p skirmtak-ui -- http://127.0.0.1:8080`
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let basis = std::env::args().nth(1).unwrap_or_else(|| "http://127.0.0.1:8080".into());
    eframe::run_native("SkirmTAK", eframe::NativeOptions::default(), Box::new(move |cc| Ok(Box::new(app::App::new(cc, Some(basis))))))
}

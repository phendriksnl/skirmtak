//! Taal: de vertaaltabellen staan in `skirmtak_api::i18n` (gedeeld met de server, daar ook de tests).

pub use skirmtak_api::i18n::{t, t_dyn, tf, zet_engels};

/// Taal van de browser begint met `nl`?
pub fn browser_nederlands() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().and_then(|w| w.navigator().language()).is_some_and(|l| l.to_lowercase().starts_with("nl"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("LANG").is_ok_and(|l| l.to_lowercase().starts_with("nl"))
    }
}

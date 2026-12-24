//! Uitgaande rij voor één afnemer met twee klassen berichten (zie `hub::blijvend`):
//!
//! - **vervangbaar** (posities, markers, status): per sleutel (uid) alleen de nieuwste stand. Een trage afnemer
//!   krijgt minder tussenstanden, nooit een verouderde laatste stand.
//! - **blijvend** (chat, SOS, verwijderen, leesbevestigingen, gerichte berichten): op volgorde en begrensd. Is de
//!   rij vol, dan meldt `blijvend` dat terug; de afnemer kiest dan zelf (verbinding herstellen, opsparen).
//!
//! Blijvende berichten gaan vóór vervangbare. Een verwijdering haalt wachtende standen van die uid's weg, zodat
//! een verwijderde marker niet terugkomt.

use std::collections::{HashMap, VecDeque};

pub struct Uitgang<T> {
    vervangbaar: HashMap<String, T>,
    volgorde: VecDeque<String>,
    blijvend: VecDeque<T>,
    max_blijvend: usize,
    /// Tussenstanden die door een nieuwere stand zijn vervangen (niet verstuurd).
    pub vervangen: u64,
}

impl<T> Uitgang<T> {
    pub fn new(max_blijvend: usize) -> Self {
        Self { vervangbaar: HashMap::new(), volgorde: VecDeque::new(), blijvend: VecDeque::new(), max_blijvend: max_blijvend.max(1), vervangen: 0 }
    }

    /// Nieuwste stand voor `sleutel`; behoudt de plek in de rij van de vorige stand.
    pub fn vervangbaar(&mut self, sleutel: String, t: T) {
        match self.vervangbaar.insert(sleutel.clone(), t) {
            Some(_) => self.vervangen += 1,
            None => self.volgorde.push_back(sleutel),
        }
    }

    /// Blijvend bericht. `vergeet`: wachtende standen die hiermee vervallen (verwijderde uid's).
    /// `Err(t)` = de rij is vol; het bericht is niet opgenomen.
    pub fn blijvend(&mut self, t: T, vergeet: &[String]) -> Result<(), T> {
        if self.blijvend.len() >= self.max_blijvend {
            return Err(t);
        }
        for k in vergeet {
            self.vervangbaar.remove(k);
        }
        self.blijvend.push_back(t);
        Ok(())
    }

    pub fn volgende(&mut self) -> Option<T> {
        if let Some(t) = self.blijvend.pop_front() {
            return Some(t);
        }
        while let Some(k) = self.volgorde.pop_front() {
            if let Some(t) = self.vervangbaar.remove(&k) {
                return Some(t);
            }
        }
        None
    }

    pub fn leeg(&self) -> bool {
        self.blijvend.is_empty() && self.vervangbaar.is_empty()
    }

    pub fn len(&self) -> usize {
        self.blijvend.len() + self.vervangbaar.len()
    }

    /// Alle wachtende blijvende berichten (bij afbreken, om ze op te sparen).
    pub fn neem_blijvend(&mut self) -> Vec<T> {
        self.blijvend.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laatste_stand_en_volgorde() {
        let mut u = Uitgang::new(10);
        u.vervangbaar("A".into(), "A1");
        u.vervangbaar("B".into(), "B1");
        u.vervangbaar("A".into(), "A2");
        u.blijvend("chat", &[]).unwrap();
        assert_eq!(u.len(), 3);
        let alles: Vec<_> = std::iter::from_fn(|| u.volgende()).collect();
        assert_eq!(alles, ["chat", "A2", "B1"], "blijvend eerst, A houdt zijn plek met de nieuwste stand");
        assert_eq!(u.vervangen, 1);
        assert!(u.leeg());
    }

    #[test]
    fn verwijderen_en_vol() {
        let mut u = Uitgang::new(2);
        u.vervangbaar("M".into(), "marker");
        u.blijvend("delete M", &["M".into()]).unwrap();
        u.blijvend("sos", &[]).unwrap();
        assert_eq!(u.blijvend("chat", &[]), Err("chat"), "vol: terug naar de afnemer");
        assert_eq!(std::iter::from_fn(|| u.volgende()).collect::<Vec<_>>(), ["delete M", "sos"], "verwijderde marker komt niet terug");
    }
}

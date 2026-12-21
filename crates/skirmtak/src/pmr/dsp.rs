//! Signaalbewerking voor PMR446 zonder externe bibliotheken: menger (NCO), decimerende FIR-filters,
//! FM-discriminator, de-emfase, hoogdoorlaat (CTCSS eruit), ruissquelch en CTCSS-herkenning (Goertzel).

use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C {
    pub re: f32,
    pub im: f32,
}

impl C {
    pub const fn new(re: f32, im: f32) -> C {
        C { re, im }
    }
    #[inline]
    pub fn mul(self, o: C) -> C {
        C::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    #[inline]
    pub fn conj(self) -> C {
        C::new(self.re, -self.im)
    }
    #[inline]
    pub fn norm2(self) -> f32 {
        self.re * self.re + self.im * self.im
    }
    #[inline]
    pub fn scale(self, k: f32) -> C {
        C::new(self.re * k, self.im * k)
    }
}

/// Laagdoorlaat (windowed sinc, Blackman). `cutoff` als fractie van de samplefrequentie (0-0,5).
pub fn lowpass(taps: usize, cutoff: f32) -> Vec<f32> {
    let m = (taps - 1) as f32;
    let mut h: Vec<f32> = (0..taps)
        .map(|i| {
            let x = i as f32 - m / 2.0;
            let sinc = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
            let w = 0.42 - 0.5 * (2.0 * PI * i as f32 / m).cos() + 0.08 * (4.0 * PI * i as f32 / m).cos();
            sinc * w
        })
        .collect();
    let sum: f32 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    h
}

/// Menger: verschuift het spectrum met `-freq` (Hz) zodat dat kanaal op 0 Hz komt.
pub struct Nco {
    phase: C,
    step: C,
    n: u32,
}

impl Nco {
    pub fn new(freq: f32, rate: f32) -> Nco {
        let w = -2.0 * PI * freq / rate;
        Nco { phase: C::new(1.0, 0.0), step: C::new(w.cos(), w.sin()), n: 0 }
    }
    #[inline]
    pub fn mix(&mut self, x: C) -> C {
        let y = x.mul(self.phase);
        self.phase = self.phase.mul(self.step);
        self.n += 1;
        if self.n & 1023 == 0 {
            // afrondingsfouten: amplitude terug naar 1
            let k = 1.0 / self.phase.norm2().sqrt();
            self.phase = self.phase.scale(k);
        }
        y
    }
}

/// FIR met decimatie: rekent alleen de uitgangssamples uit die overblijven.
pub struct Decimator {
    taps: Vec<f32>,
    buf: Vec<C>,
    pos: usize,
    decim: usize,
    count: usize,
}

impl Decimator {
    pub fn new(taps: Vec<f32>, decim: usize) -> Decimator {
        let n = taps.len();
        Decimator { taps, buf: vec![C::default(); 2 * n], pos: 0, decim, count: 0 }
    }

    /// Eén sample erin; soms één eruit.
    #[inline]
    pub fn push(&mut self, x: C) -> Option<C> {
        let n = self.taps.len();
        // dubbele buffer: altijd een aaneengesloten venster
        self.buf[self.pos] = x;
        self.buf[self.pos + n] = x;
        self.pos = (self.pos + 1) % n;
        self.count += 1;
        if self.count < self.decim {
            return None;
        }
        self.count = 0;
        let w = &self.buf[self.pos..self.pos + n];
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (t, s) in self.taps.iter().zip(w) {
            re += t * s.re;
            im += t * s.im;
        }
        Some(C::new(re, im))
    }
}

/// Reële FIR met decimatie (audio).
pub struct RealDecimator {
    taps: Vec<f32>,
    buf: Vec<f32>,
    pos: usize,
    decim: usize,
    count: usize,
}

impl RealDecimator {
    pub fn new(taps: Vec<f32>, decim: usize) -> RealDecimator {
        let n = taps.len();
        RealDecimator { taps, buf: vec![0.0; 2 * n], pos: 0, decim, count: 0 }
    }
    #[inline]
    pub fn push(&mut self, x: f32) -> Option<f32> {
        let n = self.taps.len();
        self.buf[self.pos] = x;
        self.buf[self.pos + n] = x;
        self.pos = (self.pos + 1) % n;
        self.count += 1;
        if self.count < self.decim {
            return None;
        }
        self.count = 0;
        Some(self.taps.iter().zip(&self.buf[self.pos..self.pos + n]).map(|(t, s)| t * s).sum())
    }
}

/// Biquad (RBJ), voor hoogdoorlaat en banddoorlaat.
#[derive(Clone)]
pub struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    pub fn highpass(f: f32, rate: f32, q: f32) -> Biquad {
        let w = 2.0 * PI * f / rate;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        Biquad {
            b: [(1.0 + c) / 2.0 / a0, -(1.0 + c) / a0, (1.0 + c) / 2.0 / a0],
            a: [-2.0 * c / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }
    pub fn lowpass(f: f32, rate: f32, q: f32) -> Biquad {
        let w = 2.0 * PI * f / rate;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        Biquad {
            b: [(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0],
            a: [-2.0 * c / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        // transposed direct form II
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// FM-discriminator: fasedraaiing tussen opeenvolgende samples, geschaald naar ±1 bij `deviation` Hz.
pub struct FmDemod {
    prev: C,
    k: f32,
}

impl FmDemod {
    pub fn new(rate: f32, deviation: f32) -> FmDemod {
        FmDemod { prev: C::new(1.0, 0.0), k: rate / (2.0 * PI * deviation) }
    }
    #[inline]
    pub fn run(&mut self, x: C) -> f32 {
        let d = x.mul(self.prev.conj());
        self.prev = x;
        d.im.atan2(d.re) * self.k
    }
}

/// Goertzel: energie van één toon in een blok.
pub fn goertzel(x: &[f32], freq: f32, rate: f32) -> f32 {
    let w = 2.0 * PI * freq / rate;
    let coeff = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for &v in x {
        let s = v + coeff * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    (s1 * s1 + s2 * s2 - coeff * s1 * s2) / (x.len() as f32 * x.len() as f32)
}

/// Sterkste CTCSS-toon (code 1-38) als die duidelijk boven de rest uitkomt.
pub fn detect_ctcss(audio: &[f32], rate: f32) -> Option<u8> {
    if audio.len() < (rate * 0.25) as usize {
        return None;
    }
    let e: Vec<f32> = skirmtak_api::CTCSS.iter().map(|&f| goertzel(audio, f, rate)).collect();
    let (best, &max) = e.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let mut sorted = e.clone();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let second = sorted.get(2).copied().unwrap_or(0.0); // buurtonen lekken mee; vergelijk met de derde
    (max > 1e-5 && max > 8.0 * second).then_some(best as u8 + 1)
}

/// Eén PMR-kanaal: van brede band (na de eerste decimatie) naar 8 kHz audio met squelch.
pub struct Channel {
    pub number: u8,
    nco: Nco,
    dec1: Decimator,
    dec2: Decimator,
    fm: FmDemod,
    deemph: Biquad,
    hp: Biquad,
    noise_hp: Biquad,
    audio_dec: RealDecimator,
    noise: f32,
    power: f32,
    open: bool,
    hang: u32,
    squelch: f32,
    /// Ruwe discriminator-uitgang (16 kHz) van de lopende uitzending, voor CTCSS.
    pub raw: Vec<f32>,
}

/// Wat een kanaal per blok oplevert.
#[derive(Debug, Default)]
pub struct ChannelOut {
    /// 8 kHz audio, alleen als de squelch open is.
    pub audio: Vec<f32>,
    pub opened: bool,
    pub closed: bool,
    pub level_db: f32,
}

/// Samplefrequenties van de keten: band (na eerste decimatie) → kanaal (16 kHz) → audio (8 kHz).
pub const CH_RATE: f32 = 16_000.0;

impl Channel {
    /// `offset`: kanaalfrequentie min middenfrequentie van de band-stroom (Hz), `rate`: samplefrequentie daarvan.
    pub fn new(number: u8, offset: f32, rate: f32, squelch: f32) -> Channel {
        // rate → /d1 → /d2 = 16 kHz
        let total = (rate / CH_RATE).round() as usize;
        let d1 = (2..=8).rev().find(|d| total % d == 0 && total / d >= 1).unwrap_or(1);
        let d2 = total / d1;
        let r1 = rate / d1 as f32;
        Channel {
            number,
            nco: Nco::new(offset, rate),
            dec1: Decimator::new(lowpass(31, 7_000.0 / rate), d1),
            dec2: Decimator::new(lowpass(127, 5_500.0 / r1), d2),
            fm: FmDemod::new(CH_RATE, 2_500.0),
            deemph: Biquad::lowpass(1_500.0, CH_RATE, 0.5),
            hp: Biquad::highpass(300.0, CH_RATE, 0.707),
            noise_hp: Biquad::highpass(5_000.0, CH_RATE, 0.707),
            audio_dec: RealDecimator::new(lowpass(31, 3_400.0 / CH_RATE), 2),
            noise: 1.0,
            power: 0.0,
            open: false,
            hang: 0,
            squelch,
            raw: Vec::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn process(&mut self, band: &[C]) -> ChannelOut {
        let mut out = ChannelOut::default();
        for &x in band {
            let Some(y) = self.dec1.push(self.nco.mix(x)) else { continue };
            let Some(s) = self.dec2.push(y) else { continue };
            // 16 kHz
            self.power = 0.999 * self.power + 0.001 * s.norm2();
            let d = self.fm.run(s);
            let n = self.noise_hp.run(d);
            self.noise = 0.995 * self.noise + 0.005 * (n * n);
            // squelch met hysterese en natijd (300 ms)
            let open_now = self.noise < self.squelch * 0.8 || (self.open && self.noise < self.squelch);
            if open_now {
                self.hang = (0.3 * CH_RATE) as u32;
                if !self.open {
                    self.open = true;
                    out.opened = true;
                    self.raw.clear();
                }
            } else if self.open {
                if self.hang == 0 {
                    self.open = false;
                    out.closed = true;
                } else {
                    self.hang -= 1;
                }
            }
            let a = self.hp.run(self.deemph.run(d) * 2.0);
            if self.open {
                if self.raw.len() < (CH_RATE * 2.0) as usize {
                    self.raw.push(d);
                }
                if let Some(v) = self.audio_dec.push(a) {
                    out.audio.push(v.clamp(-1.0, 1.0));
                }
            } else {
                let _ = self.audio_dec.push(0.0);
            }
        }
        out.level_db = 10.0 * (self.power + 1e-12).log10();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goertzel_vindt_toon() {
        let rate = 8000.0;
        let x: Vec<f32> = (0..4000).map(|i| (2.0 * PI * 1000.0 * i as f32 / rate).sin()).collect();
        assert!(goertzel(&x, 1000.0, rate) > 100.0 * goertzel(&x, 1300.0, rate));
    }

    #[test]
    fn lowpass_dc_versterking_een() {
        let h = lowpass(63, 0.1);
        assert!((h.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    }
}

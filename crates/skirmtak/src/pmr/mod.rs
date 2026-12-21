//! PMR446-ontvanger: IQ van een SDR (rtl_tcp, een commando zoals `rx_sdr`, of een bestand) → hele band
//! naar ±128 kHz → 16 kanalen → FM → squelch → 8 kHz audio per kanaal.
//! Per kanaal: live meeluisteren (WebSocket, als kanalen in Mumble), opname per uitzending (WAV),
//! en een activiteitsmelding met CTCSS-code op de commandopost.
//! Draait prima lokaal op een Flipper One met SDR-module (24-1700 MHz, 10 MHz bandbreedte).

pub mod dsp;

use crate::App;
use dsp::{Channel, Decimator, Nco, C};
pub use skirmtak_api::PmrStatus;
use skirmtak_api::{pmr_channel_hz, Notice, PmrActivity, PmrRecording};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::sync::broadcast;

/// Midden van de PMR446-band (tussen kanaal 8 en 9).
pub const BAND_CENTER: f64 = 446_100_000.0;
const BAND_RATE_TARGET: f64 = 256_000.0;

/// Live audio: (kanaal, 8 kHz PCM).
pub type Audio = (u8, Arc<Vec<i16>>);


pub struct Pmr {
    pub audio: broadcast::Sender<Audio>,
    pub status: RwLock<PmrStatus>,
    pub dir: PathBuf,
    /// Tijdens (en vlak na) het zenden: ontvangst dicht (unix-ms), zodat we onszelf niet terughoren.
    pub rx_dicht_tot: std::sync::atomic::AtomicU64,
}

fn nu_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Pmr {
    pub fn new(app_cfg: &skirmtak_api::Config) -> Arc<Pmr> {
        let (audio, _) = broadcast::channel(256);
        Arc::new(Pmr {
            audio,
            status: RwLock::new(PmrStatus { enabled: app_cfg.pmr.enabled, source: app_cfg.pmr.source.clone(), ..Default::default() }),
            dir: app_cfg.data_dir.join("pmr"),
            rx_dicht_tot: Default::default(),
        })
    }

    pub fn recordings(&self) -> Vec<PmrRecording> {
        let mut v = vec![];
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return v };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(r) = parse_name(&name, e.metadata().map(|m| m.len()).unwrap_or(0)) {
                v.push(r);
            }
        }
        v.sort_by(|a, b| b.name.cmp(&a.name));
        v
    }
}

/// `20261220-143005-ch03-c12-4.2s.wav`
fn parse_name(name: &str, size: u64) -> Option<PmrRecording> {
    let stem = name.strip_suffix(".wav")?;
    let mut parts = stem.split('-');
    let (d, t) = (parts.next()?, parts.next()?);
    let channel: u8 = parts.next()?.strip_prefix("ch")?.parse().ok()?;
    let mut ctcss = None;
    let mut duration_s = (size.saturating_sub(44)) as f32 / 16_000.0;
    for p in parts {
        if let Some(c) = p.strip_prefix('c') {
            ctcss = c.parse().ok();
        }
        if let Some(s) = p.strip_suffix('s') {
            duration_s = s.parse().unwrap_or(duration_s);
        }
    }
    if d.len() != 8 || t.len() != 6 {
        return None;
    }
    let time = format!("{}-{}-{}T{}:{}:{}Z", &d[..4], &d[4..6], &d[6..], &t[..2], &t[2..4], &t[4..]);
    Some(PmrRecording { name: name.into(), channel, time, duration_s, ctcss, size })
}

/// WAV (8 kHz, mono, 16 bit) die tijdens de uitzending groeit.
struct Wav {
    f: std::fs::File,
    path: PathBuf,
    samples: u32,
}

impl Wav {
    fn create(path: PathBuf) -> std::io::Result<Wav> {
        let mut f = std::fs::File::create(&path)?;
        f.write_all(&wav_header(0))?;
        Ok(Wav { f, path, samples: 0 })
    }
    fn write(&mut self, pcm: &[i16]) {
        let b: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        if self.f.write_all(&b).is_ok() {
            self.samples += pcm.len() as u32;
        }
    }
    fn finish(mut self) -> (PathBuf, u32) {
        use std::io::Seek;
        let _ = self.f.seek(std::io::SeekFrom::Start(0));
        let _ = self.f.write_all(&wav_header(self.samples));
        (self.path, self.samples)
    }
}

pub fn wav_header(samples: u32) -> [u8; 44] {
    let data = samples * 2;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&1u16.to_le_bytes());
    h[24..28].copy_from_slice(&8000u32.to_le_bytes());
    h[28..32].copy_from_slice(&16000u32.to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

/// De hele keten: band-decimatie + kanalen. Los van IO, zodat hij te testen is.
pub struct Receiver {
    band_nco: Nco,
    band_dec: Decimator,
    pub channels: Vec<Channel>,
    buf: Vec<C>,
}

impl Receiver {
    /// `center_hz`: werkelijke afstemfrequentie (na ppm-correctie).
    pub fn new(sample_rate: u32, center_hz: f64, channels: &[u8], squelch: f32) -> anyhow::Result<Receiver> {
        let rate = sample_rate as f64;
        let db = ((rate / BAND_RATE_TARGET).round() as usize).max(1);
        let band_rate = rate / db as f64;
        if (band_rate / dsp::CH_RATE as f64).fract().abs() > 1e-9 {
            anyhow::bail!("sample rate {sample_rate} doesn't fit; choose 256000, 1024000 or 2048000");
        }
        let band_offset = BAND_CENTER - center_hz;
        if band_offset.abs() + 100_000.0 > rate / 2.0 {
            anyhow::bail!("PMR band (446.0-446.2 MHz) is outside the range around {center_hz} Hz");
        }
        let chans: Vec<u8> = if channels.is_empty() { (1..=16).collect() } else { channels.to_vec() };
        let taps = if db > 1 { 127 } else { 1 };
        Ok(Receiver {
            band_nco: Nco::new(band_offset as f32, rate as f32),
            band_dec: Decimator::new(if db > 1 { dsp::lowpass(taps, (115_000.0 / rate) as f32) } else { vec![1.0] }, db),
            channels: chans
                .iter()
                .map(|&c| Channel::new(c, (pmr_channel_hz(c) as f64 - BAND_CENTER) as f32, band_rate as f32, squelch))
                .collect(),
            buf: Vec::new(),
        })
    }

    /// Blok IQ erin; per kanaal de uitkomst.
    pub fn process(&mut self, iq: &[C]) -> Vec<dsp::ChannelOut> {
        self.buf.clear();
        for &x in iq {
            if let Some(y) = self.band_dec.push(self.band_nco.mix(x)) {
                self.buf.push(y);
            }
        }
        let band = std::mem::take(&mut self.buf);
        let out = self.channels.iter_mut().map(|c| c.process(&band)).collect();
        self.buf = band;
        out
    }
}

/// Bytes → complexe samples.
pub fn convert(format: &str, bytes: &[u8]) -> Vec<C> {
    match format {
        "cs16" => bytes
            .chunks_exact(4)
            .map(|b| C::new(i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0, i16::from_le_bytes([b[2], b[3]]) as f32 / 32768.0))
            .collect(),
        "cf32" => bytes
            .chunks_exact(8)
            .map(|b| C::new(f32::from_le_bytes([b[0], b[1], b[2], b[3]]), f32::from_le_bytes([b[4], b[5], b[6], b[7]])))
            .collect(),
        _ => bytes.chunks_exact(2).map(|b| C::new((b[0] as f32 - 127.5) / 127.5, (b[1] as f32 - 127.5) / 127.5)).collect(),
    }
}

fn bytes_per_sample(format: &str) -> usize {
    match format {
        "cs16" => 4,
        "cf32" => 8,
        _ => 2,
    }
}

/// rtl_tcp-commando (5 bytes: opcode + u32 big-endian).
fn rtl_cmd(s: &mut std::net::TcpStream, op: u8, v: u32) -> std::io::Result<()> {
    let mut b = [0u8; 5];
    b[0] = op;
    b[1..].copy_from_slice(&v.to_be_bytes());
    s.write_all(&b)
}

/// Bron openen; geeft een lezer en het werkelijke midden (na ppm, als de bron dat niet zelf doet).
fn open_source(cfg: &skirmtak_api::Pmr) -> anyhow::Result<(Box<dyn Read + Send>, f64, String)> {
    let src = cfg.source.trim();
    let shifted = cfg.center_hz as f64 * (1.0 + cfg.ppm / 1e6);
    if let Some(addr) = src.strip_prefix("rtl_tcp://") {
        let mut s = std::net::TcpStream::connect(addr)?;
        s.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
        let mut hdr = [0u8; 12];
        s.read_exact(&mut hdr)?;
        if &hdr[..4] != b"RTL0" {
            anyhow::bail!("{addr} is not an rtl_tcp server");
        }
        rtl_cmd(&mut s, 0x02, cfg.sample_rate)?;
        rtl_cmd(&mut s, 0x01, cfg.center_hz)?;
        rtl_cmd(&mut s, 0x05, cfg.ppm.round() as i32 as u32)?;
        match cfg.gain_db {
            Some(g) => {
                rtl_cmd(&mut s, 0x03, 1)?;
                rtl_cmd(&mut s, 0x04, (g * 10.0) as i32 as u32)?;
            }
            None => rtl_cmd(&mut s, 0x03, 0)?,
        }
        // ppm stelt rtl_tcp zelf in
        return Ok((Box::new(s), cfg.center_hz as f64, "cu8".into()));
    }
    if let Some(cmd) = src.strip_prefix("exec:") {
        let cmd = cmd.replace("{center}", &cfg.center_hz.to_string()).replace("{rate}", &cfg.sample_rate.to_string());
        let child = std::process::Command::new("sh")
            .arg("-c")
            .arg(&cmd)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        return Ok((Box::new(child.stdout.unwrap()), shifted, cfg.format.clone()));
    }
    if let Some(p) = src.strip_prefix("file:") {
        return Ok((Box::new(std::fs::File::open(p)?), shifted, cfg.format.clone()));
    }
    anyhow::bail!("unknown source {src} (rtl_tcp://, exec: or file:)")
}

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

/// Ontvanger draaien in een eigen thread; bij fouten na 5 s opnieuw.
pub fn spawn(app: Arc<App>) {
    let cfg = app.cfg.pmr.clone();
    if !cfg.enabled {
        return;
    }
    std::thread::Builder::new()
        .name("pmr".into())
        .spawn(move || loop {
            if let Err(e) = run(&app, &cfg) {
                tracing::warn!("PMR receiver: {e:#}");
                let mut s = app.pmr.status.write().unwrap();
                s.running = false;
                s.error = Some(format!("{e:#}"));
            }
            // bestand: na een pauze opnieuw afspelen (demo/test)
            std::thread::sleep(std::time::Duration::from_secs(5));
        })
        .expect("failed to spawn PMR thread");
}

fn run(app: &App, cfg: &skirmtak_api::Pmr) -> anyhow::Result<()> {
    if let Some(a) = cfg.source.trim().strip_prefix("audio:") {
        return run_audio(app, cfg, a);
    }
    let (mut src, center, format) = open_source(cfg)?;
    let mut rx = Receiver::new(cfg.sample_rate, center, &cfg.channels, cfg.squelch)?;
    let pmr = &app.pmr;
    std::fs::create_dir_all(&pmr.dir)?;
    tracing::info!("PMR receiver active: {} ({} channels)", cfg.source, rx.channels.len());
    {
        let mut s = pmr.status.write().unwrap();
        s.running = true;
        s.error = None;
    }
    let bps = bytes_per_sample(&format);
    let mut bytes = vec![0u8; (cfg.sample_rate as usize / 20) * bps]; // 50 ms
    let mut recs: Vec<Option<(Wav, chrono::DateTime<chrono::Utc>)>> = (0..rx.channels.len()).map(|_| None).collect();
    let mut last_status = std::time::Instant::now();
    let file = cfg.source.starts_with("file:");
    loop {
        if let Err(e) = src.read_exact(&mut bytes) {
            if file && e.kind() == std::io::ErrorKind::UnexpectedEof {
                tracing::debug!("PMR file finished, restarting");
                return Ok(());
            }
            return Err(e.into());
        }
        if file {
            // in echte tijd afspelen
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let iq = convert(&format, &bytes);
        let outs = rx.process(&iq);
        for (i, out) in outs.into_iter().enumerate() {
            let ch = rx.channels[i].number;
            if out.opened {
                let t = now();
                tracing::info!("PMR channel {ch} active ({:.0} dB)", out.level_db);
                if cfg.record {
                    let name = format!("{}-ch{ch:02}.wav", t.format("%Y%m%d-%H%M%S"));
                    recs[i] = Wav::create(pmr.dir.join(name)).ok().map(|w| (w, t));
                }
                app.hub.notify(Notice::Pmr(PmrActivity {
                    channel: ch,
                    active: true,
                    ctcss: None,
                    level_db: out.level_db,
                    time: t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    duration_s: None,
                    recording: None,
                }));
            }
            if !out.audio.is_empty() {
                let pcm: Vec<i16> = out.audio.iter().map(|v| (v * 32000.0) as i16).collect();
                if let Some((w, _)) = recs[i].as_mut() {
                    w.write(&pcm);
                }
                let _ = pmr.audio.send((ch, Arc::new(pcm)));
            }
            if out.closed {
                let ctcss = dsp::detect_ctcss(&rx.channels[i].raw, dsp::CH_RATE);
                let mut recording = None;
                let mut duration = None;
                if let Some((w, t0)) = recs[i].take() {
                    let (path, samples) = w.finish();
                    let secs = samples as f32 / 8000.0;
                    duration = Some(secs);
                    if secs < 0.4 {
                        let _ = std::fs::remove_file(&path); // klik/ruis
                    } else {
                        let name = format!(
                            "{}-ch{ch:02}{}-{secs:.1}s.wav",
                            t0.format("%Y%m%d-%H%M%S"),
                            ctcss.map(|c| format!("-c{c}")).unwrap_or_default()
                        );
                        let _ = std::fs::rename(&path, path.with_file_name(&name));
                        recording = Some(name);
                    }
                }
                tracing::info!("PMR channel {ch} quiet (CTCSS {ctcss:?}, {duration:?} s)");
                app.hub.notify(Notice::Pmr(PmrActivity {
                    channel: ch,
                    active: false,
                    ctcss,
                    level_db: out.level_db,
                    time: now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    duration_s: duration,
                    recording,
                }));
            }
        }
        if last_status.elapsed().as_millis() > 500 {
            last_status = std::time::Instant::now();
            let mut s = pmr.status.write().unwrap();
            s.channels = rx.channels.iter().map(|c| (c.number, c.is_open(), 0.0)).collect();
        }
    }
}

// ---------------- audiobron: een gewone portofoon (bijv. Baofeng) via een geluidskaart ----------------

/// Lezer voor de audiobron: `tcp://host:poort`, `exec:commando` of `file:pad` (s16le, mono, 8 kHz).
fn open_audio(src: &str) -> anyhow::Result<Box<dyn Read + Send>> {
    if let Some(addr) = src.strip_prefix("tcp://") {
        let s = std::net::TcpStream::connect(addr)?;
        s.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
        return Ok(Box::new(s));
    }
    if let Some(cmd) = src.strip_prefix("exec:") {
        let child = std::process::Command::new("sh").arg("-c").arg(cmd).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn()?;
        return Ok(Box::new(child.stdout.unwrap()));
    }
    if let Some(p) = src.strip_prefix("file:") {
        return Ok(Box::new(std::fs::File::open(p)?));
    }
    anyhow::bail!("unknown audio source {src} (audio:tcp://, audio:exec: or audio:file:)")
}

/// Uitzendingen herkennen in audio die al gedemoduleerd is (squelch van de portofoon zelf):
/// open boven de drempel, dicht na 0,8 s stilte; 200 ms voorloop zodat het eerste woord er niet af valt.
pub struct AudioPoort {
    drempel: f32,
    versterking: f32,
    open: bool,
    stil: u32,
    voorloop: std::collections::VecDeque<Vec<i16>>,
}

pub struct AudioUit {
    pub opened: bool,
    pub closed: bool,
    pub audio: Vec<i16>,
    pub level_db: f32,
}

impl AudioPoort {
    pub fn new(drempel: u16, versterking: f32) -> AudioPoort {
        AudioPoort { drempel: drempel as f32, versterking, open: false, stil: 0, voorloop: Default::default() }
    }

    /// Blok van 50 ms (400 samples).
    pub fn verwerk(&mut self, blok: &[i16]) -> AudioUit {
        let rms = (blok.iter().map(|&s| (s as f32) * (s as f32)).sum::<f32>() / blok.len().max(1) as f32).sqrt();
        let level_db = 20.0 * (rms.max(1.0) / 32768.0).log10();
        let luid: Vec<i16> = blok.iter().map(|&s| (s as f32 * self.versterking).clamp(-32000.0, 32000.0) as i16).collect();
        let mut uit = AudioUit { opened: false, closed: false, audio: vec![], level_db };
        if rms >= self.drempel {
            self.stil = 0;
            if !self.open {
                self.open = true;
                uit.opened = true;
                uit.audio = self.voorloop.drain(..).flatten().collect();
            }
        } else if self.open {
            self.stil += 1;
        }
        if self.open {
            uit.audio.extend_from_slice(&luid);
            if self.stil >= 16 {
                self.open = false;
                uit.closed = true;
            }
        } else {
            self.voorloop.push_back(luid);
            if self.voorloop.len() > 4 {
                self.voorloop.pop_front();
            }
        }
        uit
    }

    pub fn is_open(&self) -> bool {
        self.open
    }
}

fn run_audio(app: &App, cfg: &skirmtak_api::Pmr, src: &str) -> anyhow::Result<()> {
    let ch = match cfg.channels.as_slice() {
        [c] => *c,
        _ => anyhow::bail!("audio source: set exactly one channel in channels (the radio's channel), e.g. [3]"),
    };
    let mut lezer = open_audio(src)?;
    let file = src.starts_with("file:");
    let pmr = &app.pmr;
    std::fs::create_dir_all(&pmr.dir)?;
    tracing::info!("PMR audio source active: {src} (channel {ch})");
    {
        let mut s = pmr.status.write().unwrap();
        s.running = true;
        s.error = None;
    }
    let mut poort = AudioPoort::new(cfg.audio_drempel, cfg.audio_versterking);
    let mut bytes = vec![0u8; 800];
    let mut rec: Option<(Wav, chrono::DateTime<chrono::Utc>)> = None;
    let mut last_status = std::time::Instant::now();
    loop {
        if let Err(e) = lezer.read_exact(&mut bytes) {
            if file && e.kind() == std::io::ErrorKind::UnexpectedEof {
                return Ok(());
            }
            return Err(e.into());
        }
        if file {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut blok: Vec<i16> = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        if nu_ms() < pmr.rx_dicht_tot.load(std::sync::atomic::Ordering::Relaxed) {
            blok.iter_mut().for_each(|s| *s = 0); // we zenden zelf
        }
        let out = poort.verwerk(&blok);
        if out.opened {
            let t = now();
            tracing::info!("PMR channel {ch} active ({:.0} dB, audio source)", out.level_db);
            if cfg.record {
                rec = Wav::create(pmr.dir.join(format!("{}-ch{ch:02}.wav", t.format("%Y%m%d-%H%M%S")))).ok().map(|w| (w, t));
            }
            app.hub.notify(Notice::Pmr(PmrActivity {
                channel: ch,
                active: true,
                ctcss: None,
                level_db: out.level_db,
                time: t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                duration_s: None,
                recording: None,
            }));
        }
        if !out.audio.is_empty() {
            if let Some((w, _)) = rec.as_mut() {
                w.write(&out.audio);
            }
            let _ = pmr.audio.send((ch, Arc::new(out.audio)));
        }
        if out.closed {
            let (mut recording, mut duration) = (None, None);
            if let Some((w, t0)) = rec.take() {
                let (path, samples) = w.finish();
                let secs = samples as f32 / 8000.0;
                duration = Some(secs);
                if secs < 1.2 {
                    let _ = std::fs::remove_file(&path); // klik of squelchstaart
                } else {
                    let name = format!("{}-ch{ch:02}-{secs:.1}s.wav", t0.format("%Y%m%d-%H%M%S"));
                    let _ = std::fs::rename(&path, path.with_file_name(&name));
                    recording = Some(name);
                }
            }
            tracing::info!("PMR channel {ch} quiet ({duration:?} s, audio source)");
            app.hub.notify(Notice::Pmr(PmrActivity {
                channel: ch,
                active: false,
                ctcss: None,
                level_db: out.level_db,
                time: now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                duration_s: duration,
                recording,
            }));
        }
        if last_status.elapsed().as_millis() > 500 {
            last_status = std::time::Instant::now();
            pmr.status.write().unwrap().channels = vec![(ch, poort.is_open(), 0.0)];
        }
    }
}

// ---------------- zenden: spraak uit Mumble → de portofoon ----------------

const TX_FRAME: usize = 160; // 20 ms bij 8 kHz

/// Opus-decoder (8 kHz mono).
struct OpusDec(*mut unsafe_libopus::OpusDecoder);
unsafe impl Send for OpusDec {}

impl OpusDec {
    fn new() -> OpusDec {
        unsafe {
            let mut e = 0;
            let p = unsafe_libopus::opus_decoder_create(8000, 1, &mut e);
            assert!(!p.is_null() && e == 0, "opus_decoder_create: {e}");
            OpusDec(p)
        }
    }
    fn decode(&mut self, d: &[u8]) -> Vec<i16> {
        let mut pcm = vec![0i16; 1920];
        let n = unsafe { unsafe_libopus::opus_decode(self.0, d.as_ptr(), d.len() as i32, pcm.as_mut_ptr(), 1920, 0) };
        pcm.truncate(n.max(0) as usize);
        pcm
    }
}

impl Drop for OpusDec {
    fn drop(&mut self) {
        unsafe { unsafe_libopus::opus_decoder_destroy(self.0) }
    }
}

/// Wie er zendt en wat er de portofoon in gaat; los van IO, zodat het te testen is.
/// Eén spreker tegelijk; 300 ms voorloop (PTT/VOX komt op en buffert tegen haperend 4G), einde na de
/// terminator of 0,5 s zonder spraak, en na `max` zendtijd dicht tot de spreker loslaat.
pub struct Zendtoestand {
    pub spreker: Option<(u32, String)>,
    dec: Option<OpusDec>,
    buf: std::collections::VecDeque<i16>,
    einde: bool,
    laatst: std::time::Instant,
    begin: std::time::Instant,
    geblokkeerd: Option<(u32, std::time::Instant)>,
    voorloop: u32,
    max: std::time::Duration,
    houdtoon: f32,
    versterking: f32,
    fase: f32,
    pub max_bereikt: bool,
}

impl Zendtoestand {
    pub fn new(cfg: &skirmtak_api::Pmr) -> Zendtoestand {
        let nu = std::time::Instant::now();
        Zendtoestand {
            spreker: None,
            dec: None,
            buf: Default::default(),
            einde: false,
            laatst: nu,
            begin: nu,
            geblokkeerd: None,
            voorloop: 0,
            max: std::time::Duration::from_secs(cfg.tx_max_s.max(5) as u64),
            houdtoon: cfg.tx_houdtoon as f32,
            versterking: cfg.tx_versterking,
            fase: 0.0,
            max_bereikt: false,
        }
    }

    /// Een spraakpakket uit Mumble. `true` = er begint een uitzending.
    pub fn pakket(&mut self, p: crate::mumble::ZendPakket, nu: std::time::Instant) -> bool {
        if let Some((s, t)) = self.geblokkeerd {
            if s == p.sessie && nu.duration_since(t).as_millis() < 1000 && !p.einde {
                self.geblokkeerd = Some((s, nu));
                return false;
            }
            self.geblokkeerd = None;
            if s == p.sessie {
                return false; // terminator van de geblokkeerde spreker
            }
        }
        if self.spreker.as_ref().is_some_and(|(s, _)| *s != p.sessie) {
            return false; // iemand anders zendt al
        }
        let start = self.spreker.is_none();
        if start {
            if p.einde {
                return false;
            }
            self.spreker = Some((p.sessie, p.naam.clone()));
            self.dec = Some(OpusDec::new());
            self.buf.clear();
            self.einde = false;
            self.begin = nu;
            self.voorloop = 15;
            self.max_bereikt = false;
        }
        let v = self.versterking;
        let pcm = self.dec.as_mut().map(|d| d.decode(&p.opus)).unwrap_or_default();
        self.buf.extend(pcm.iter().map(|&s| (s as f32 * v).clamp(-32000.0, 32000.0) as i16));
        self.laatst = nu;
        self.einde |= p.einde;
        start
    }

    /// Uitzending afbreken; de spreker zendt pas weer na loslaten.
    pub fn afbreken(&mut self, nu: std::time::Instant) {
        if let Some((s, _)) = self.spreker.take() {
            if !self.einde {
                self.geblokkeerd = Some((s, nu));
            }
        }
        self.dec = None;
        self.buf.clear();
    }

    /// Elke 20 ms: het volgende blok voor de portofoon, of `None` (niet of niet meer zenden).
    pub fn tik(&mut self, nu: std::time::Instant) -> Option<Vec<i16>> {
        self.spreker.as_ref()?;
        if nu.duration_since(self.begin) > self.max {
            self.max_bereikt = true;
            self.afbreken(nu);
            return None;
        }
        if (self.einde || nu.duration_since(self.laatst).as_millis() > 500) && self.buf.is_empty() && self.voorloop == 0 {
            self.afbreken(nu);
            return None;
        }
        let mut f: Vec<i16> = if self.voorloop > 0 {
            self.voorloop -= 1;
            vec![0; TX_FRAME]
        } else {
            (0..TX_FRAME).map(|_| self.buf.pop_front().unwrap_or(0)).collect()
        };
        if self.houdtoon > 0.0 {
            for s in f.iter_mut() {
                self.fase = (self.fase + 100.0 / 8000.0).fract();
                let t = (self.fase * std::f32::consts::TAU).sin() * self.houdtoon;
                *s = (*s as f32 + t).clamp(-32000.0, 32000.0) as i16;
            }
        }
        Some(f)
    }
}

/// De zender: spraak uit het Mumble-zendkanaal in echte tijd naar de portofoon (`[pmr] tx`), met opname
/// en meldingen op de commandopost.
pub fn spawn_zender(app: Arc<App>, rx: std::sync::mpsc::Receiver<crate::mumble::ZendPakket>) {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    let cfg = app.cfg.pmr.clone();
    let Some(&ch) = cfg.channels.first() else { return };
    let addr = cfg.tx.trim().trim_start_matches("tcp://").to_string();
    tracing::warn!("PMR: transmit enabled on channel {ch} via {addr} (Mumble channel PMR {ch})");
    std::thread::Builder::new()
        .name("pmr-tx".into())
        .spawn(move || {
            let pmr = &app.pmr;
            let mut z = Zendtoestand::new(&cfg);
            let mut uit: Option<(std::net::TcpStream, Option<Wav>, chrono::DateTime<chrono::Utc>)> = None;
            let mut volgende = Instant::now();
            let melding = |active: bool, duration_s: Option<f32>, recording: Option<String>| {
                app.hub.notify(Notice::Pmr(PmrActivity {
                    channel: ch,
                    active,
                    ctcss: None,
                    level_db: 0.0,
                    time: now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    duration_s,
                    recording,
                }));
            };
            loop {
                if uit.is_none() {
                    match rx.recv() {
                        Ok(p) => {
                            if !z.pakket(p, Instant::now()) {
                                continue;
                            }
                        }
                        Err(_) => return,
                    }
                    let naam = z.spreker.as_ref().map(|s| s.1.clone()).unwrap_or_default();
                    let verbinding = addr.parse::<std::net::SocketAddr>().map_err(anyhow::Error::from).and_then(|a| {
                        let s = std::net::TcpStream::connect_timeout(&a, Duration::from_secs(3))?;
                        s.set_write_timeout(Some(Duration::from_secs(2)))?;
                        s.set_nodelay(true)?;
                        Ok(s)
                    });
                    match verbinding {
                        Ok(s) => {
                            let t = now();
                            tracing::info!("PMR channel {ch}: {naam} transmitting (from Mumble)");
                            let wav = cfg.record.then(|| Wav::create(pmr.dir.join(format!("{}-ch{ch:02}-tx.wav", t.format("%Y%m%d-%H%M%S")))).ok()).flatten();
                            uit = Some((s, wav, t));
                            pmr.status.write().unwrap().zender = Some(naam);
                            melding(true, None, None);
                            volgende = Instant::now();
                        }
                        Err(e) => {
                            tracing::warn!("PMR transmitter: no connection to {addr}: {e:#}");
                            z.afbreken(Instant::now());
                            continue;
                        }
                    }
                }
                volgende += Duration::from_millis(20);
                loop {
                    let nu = Instant::now();
                    if nu >= volgende {
                        if nu > volgende + Duration::from_millis(200) {
                            volgende = nu; // achter geraakt (trage verbinding): niet inhalen
                        }
                        break;
                    }
                    match rx.recv_timeout(volgende - nu) {
                        Ok(p) => {
                            z.pakket(p, Instant::now());
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                        Err(_) => return,
                    }
                }
                pmr.rx_dicht_tot.store(nu_ms() + 700, Ordering::Relaxed);
                let blok = z.tik(Instant::now());
                let mut stop = blok.is_none();
                if let (Some(f), Some((s, wav, _))) = (&blok, uit.as_mut()) {
                    let b: Vec<u8> = f.iter().flat_map(|x| x.to_le_bytes()).collect();
                    if let Err(e) = s.write_all(&b) {
                        tracing::warn!("PMR transmitter: {e}");
                        z.afbreken(Instant::now());
                        stop = true;
                    }
                    if let Some(w) = wav.as_mut() {
                        w.write(f);
                    }
                }
                if stop {
                    if let Some((s, wav, t0)) = uit.take() {
                        let _ = s.shutdown(std::net::Shutdown::Both);
                        let (mut duur, mut opname) = (None, None);
                        if let Some(w) = wav {
                            let (path, n) = w.finish();
                            let secs = n as f32 / 8000.0;
                            duur = Some(secs);
                            let name = format!("{}-ch{ch:02}-tx-{secs:.1}s.wav", t0.format("%Y%m%d-%H%M%S"));
                            let _ = std::fs::rename(&path, path.with_file_name(&name));
                            opname = Some(name);
                        }
                        if z.max_bereikt {
                            tracing::warn!("PMR channel {ch}: maximum transmit time ({} s) reached, stopped", cfg.tx_max_s);
                        }
                        tracing::info!("PMR channel {ch}: transmit done ({duur:?} s)");
                        pmr.status.write().unwrap().zender = None;
                        melding(false, duur, opname);
                    }
                }
            }
        })
        .expect("failed to spawn PMR TX thread");
}

/// Oude opnames opruimen.
pub fn prune(dir: &Path, days: u32) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let limit = std::time::SystemTime::now() - std::time::Duration::from_secs(days as u64 * 86400);
    let mut n = 0;
    for e in rd.flatten() {
        if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < limit) && std::fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Synthetische IQ (cu8 zoals rtl_sdr): FM-zender op kanaal `ch` met spraaktoon + CTCSS, plus ruis.
    fn synth(rate: u32, center: f64, ch: u8, secs: f64, tone: f64, ctcss: f64, with_signal: impl Fn(f64) -> bool) -> Vec<u8> {
        let n = (rate as f64 * secs) as usize;
        let off = pmr_channel_hz(ch) as f64 - center;
        let mut phase = 0.0f64;
        let mut seed = 12345u64;
        let mut noise = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64) - 0.5
        };
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f64 / rate as f64;
            let (mut re, mut im) = (noise() * 0.08, noise() * 0.08);
            if with_signal(t) {
                // FM: 2 kHz zwaai van de spraaktoon + 300 Hz CTCSS
                let m = 2000.0 * (2.0 * PI * tone * t).sin() + 300.0 * (2.0 * PI * ctcss * t).sin();
                phase += 2.0 * PI * (off + m) / rate as f64;
                re += 0.5 * phase.cos();
                im += 0.5 * phase.sin();
            }
            out.push(((re * 127.5) + 127.5).clamp(0.0, 255.0) as u8);
            out.push(((im * 127.5) + 127.5).clamp(0.0, 255.0) as u8);
        }
        out
    }

    #[test]
    fn kanaal_drie_met_ctcss() {
        let (rate, center) = (1_024_000u32, 445_850_000.0);
        // 0,5 s stilte, 1,5 s uitzending op kanaal 3 (1 kHz + CTCSS code 8 = 88,5 Hz), 0,8 s stilte
        let iq = synth(rate, center, 3, 2.8, 1000.0, 88.5, |t| (0.5..2.0).contains(&t));
        let mut rx = Receiver::new(rate, center, &[], 0.35).unwrap();
        let mut opened = vec![0u32; 17];
        let mut closed = vec![0u32; 17];
        let mut audio3 = vec![];
        let mut ctcss = None;
        for blok in iq.chunks(51_200 * 2) {
            let outs = rx.process(&convert("cu8", blok));
            for (i, o) in outs.into_iter().enumerate() {
                let ch = rx.channels[i].number as usize;
                opened[ch] += o.opened as u32;
                closed[ch] += o.closed as u32;
                if ch == 3 {
                    audio3.extend(o.audio);
                    if o.closed {
                        ctcss = dsp::detect_ctcss(&rx.channels[i].raw, dsp::CH_RATE);
                    }
                }
            }
        }
        assert_eq!((opened[3], closed[3]), (1, 1), "kanaal 3 één keer open en dicht");
        for ch in (1..=16).filter(|&c| c != 3) {
            assert_eq!(opened[ch], 0, "kanaal {ch} hoort stil te blijven");
        }
        // ~1,5 s audio (plus natijd), met de 1 kHz-toon erin
        let secs = audio3.len() as f32 / 8000.0;
        assert!((1.3..2.2).contains(&secs), "audio {secs} s");
        let mid = &audio3[2000..6000];
        let t1k = dsp::goertzel(mid, 1000.0, 8000.0);
        assert!(t1k > 20.0 * dsp::goertzel(mid, 1700.0, 8000.0), "1 kHz-toon niet terug");
        assert!(t1k > 10.0 * dsp::goertzel(mid, 88.5, 8000.0), "CTCSS hoort weggefilterd te zijn");
        assert_eq!(ctcss, Some(8), "CTCSS 88,5 Hz = code 8");
    }

    /// Audiobron: stilte, uitzending (toon), stilte → één keer open en dicht, met voorloop en natijd.
    #[test]
    fn audiopoort() {
        let mut p = AudioPoort::new(150, 3.0);
        let stil = vec![10i16; 400];
        let toon: Vec<i16> = (0..400).map(|i| (2000.0 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 8000.0).sin()) as i16).collect();
        let (mut open, mut dicht, mut audio) = (0, 0, 0);
        for i in 0..80 {
            let o = p.verwerk(if (20..40).contains(&i) { &toon } else { &stil });
            open += o.opened as u32;
            dicht += o.closed as u32;
            audio += o.audio.len();
        }
        assert_eq!((open, dicht), (1, 1));
        // 20 blokken toon + 4 voorloop + 16 natijd
        assert_eq!(audio, 40 * 400);
        assert!(!p.is_open());
    }

    /// Zenden: toon → Opus → Zendtoestand: voorloop, geluid, einde na de terminator; tweede spreker
    /// wordt genegeerd; na de maximale zendtijd dicht tot loslaten.
    #[test]
    fn zendtoestand() {
        use crate::mumble::ZendPakket;
        use std::time::{Duration, Instant};
        let enc = unsafe {
            let mut e = 0;
            unsafe_libopus::opus_encoder_create(8000, 1, unsafe_libopus::OPUS_APPLICATION_VOIP, &mut e)
        };
        let pak = |sessie: u32, i: usize, einde: bool| {
            let f: Vec<i16> = (0..160).map(|k| ((((i * 160 + k) as f32) * std::f32::consts::TAU * 800.0 / 8000.0).sin() * 10000.0) as i16).collect();
            let mut out = [0u8; 400];
            let n = unsafe { unsafe_libopus::opus_encode(enc, f.as_ptr(), 160, out.as_mut_ptr(), 400) };
            ZendPakket { sessie, naam: format!("s{sessie}"), opus: out[..n as usize].to_vec(), einde }
        };
        let cfg = skirmtak_api::Pmr { tx_max_s: 5, tx_houdtoon: 0, ..Default::default() };
        let mut z = Zendtoestand::new(&cfg);
        let t0 = Instant::now();
        assert!(z.tik(t0).is_none());
        assert!(z.pakket(pak(1, 0, false), t0));
        for i in 1..50 {
            assert!(!z.pakket(pak(1, i, i == 49), t0));
            assert!(!z.pakket(pak(2, i, false), t0), "tweede spreker mag niet");
        }
        let (mut blokken, mut energie) = (0, 0f64);
        while let Some(f) = z.tik(t0 + Duration::from_millis(20 * blokken)) {
            energie += f.iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
            blokken += 1;
        }
        assert_eq!(blokken, 15 + 50, "voorloop + 1 s spraak");
        assert!(energie > 1e9, "geen geluid ({energie})");
        assert_eq!(z.spreker, None);
        // max zendtijd
        assert!(z.pakket(pak(3, 0, false), t0));
        assert!(z.tik(t0 + Duration::from_secs(6)).is_none() && z.max_bereikt);
        assert!(!z.pakket(pak(3, 1, false), t0 + Duration::from_secs(6)), "geblokkeerd tot loslaten");
        assert!(!z.pakket(pak(3, 2, true), t0 + Duration::from_secs(6)));
        assert!(z.pakket(pak(3, 3, false), t0 + Duration::from_secs(7)), "na loslaten weer zenden");
        unsafe { unsafe_libopus::opus_encoder_destroy(enc) };
    }

    #[test]
    fn bestandsnaam() {
        let r = parse_name("20261220-143005-ch03-c12-4.2s.wav", 1000).unwrap();
        assert_eq!((r.channel, r.ctcss, r.duration_s), (3, Some(12), 4.2));
        assert_eq!(r.time, "2026-12-20T14:30:05Z");
    }
}

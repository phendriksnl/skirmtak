//! SkirmTAK 320×240 touchscreen-menu voor de M5Stack CoreMP135 (`/dev/fb1` + `/dev/input/event0`).
//!
//! Framebuffer-logica gebaseerd op `p2000/src/fb.rs` (MIT). Geen extra runtime-dependencies.
//!
//! Configuratie via omgevingsvariabelen (bijv. `EnvironmentFile=-/etc/default/skirmtak-lcd` in de systemd-unit):
//! - `SKIRMTAK_LCD_URL`: webapp-URL voor de QR-code en de statuskaart, bijv. `http://192.0.2.10:8085/`.
//!   Standaard: `http://<eigen IP>:8085/`, met het IP van de interface met de standaardroute.
//! - `SKIRMTAK_LCD_ADRESSEN`: adressen op de tabbladen QR en POORT, als `label=adres` gescheiden door komma's
//!   (maximaal twee), bijv. `ZeroTier=192.0.2.10,LAN=198.51.100.20`. Standaard: `IP=<eigen IP>`.

use embedded_graphics::{
    mono_font::{
        ascii::{FONT_10X20, FONT_6X10, FONT_6X13_BOLD, FONT_9X15_BOLD},
        MonoTextStyle,
    },
    pixelcolor::{raw::RawU16, Rgb565},
    prelude::*,
    primitives::{Circle, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle, RoundedRectangle},
    text::{Alignment, Text},
};
use qrcode::{Color as QrColor, QrCode};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpStream, UdpSocket};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const W: u32 = 320;
const H: u32 = 240;

// SkirmTAK huisstijl-palet (donker leisteen + amber #f2a541)
const BG: Rgb565 = Rgb565::new(0x02, 0x05, 0x03); // #12161a
const CHROME: Rgb565 = Rgb565::new(0x02, 0x07, 0x04); // #161c21
const CARD: Rgb565 = Rgb565::new(0x03, 0x08, 0x05); // #1b2228
const BORDER: Rgb565 = Rgb565::new(0x05, 0x0e, 0x08); // #2e3a42
const TEXT: Rgb565 = Rgb565::new(0x1c, 0x39, 0x1d); // #e3e7ea
const MUTED: Rgb565 = Rgb565::new(0x13, 0x29, 0x15); // #9aa6ae
const AMBER: Rgb565 = Rgb565::new(0x1e, 0x29, 0x08); // #f2a541
const AMBER_BG: Rgb565 = Rgb565::new(0x05, 0x09, 0x03); // #2b2418
const GREEN: Rgb565 = Rgb565::new(0x0f, 0x2c, 0x0d); // #7fb069
const RED: Rgb565 = Rgb565::new(0x1c, 0x14, 0x09); // #e5534b
const BLUE: Rgb565 = Rgb565::new(0x09, 0x28, 0x1b); // #4aa3df

/// Wat het scherm over het netwerk laat zien (uit de omgeving, zie de kop van dit bestand).
struct Netwerk {
    url: String,
    adressen: Vec<(String, String)>,
}

impl Netwerk {
    fn uit_omgeving() -> Self {
        let leeg = |k: &str| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let mut eigen: Option<String> = None;
        let mut eigen_ip = || eigen.get_or_insert_with(eigen_ip).clone();
        let url = leeg("SKIRMTAK_LCD_URL").unwrap_or_else(|| format!("http://{}:8085/", eigen_ip()));
        let mut adressen: Vec<(String, String)> = leeg("SKIRMTAK_LCD_ADRESSEN")
            .map(|v| {
                v.split(',')
                    .filter_map(|deel| {
                        let (l, a) = deel.split_once('=')?;
                        Some((l.trim().to_string(), a.trim().to_string()))
                    })
                    .filter(|(l, a)| !l.is_empty() && !a.is_empty())
                    .take(2)
                    .collect()
            })
            .unwrap_or_default();
        if adressen.is_empty() {
            adressen.push(("IP".into(), eigen_ip()));
        }
        Self { url, adressen }
    }

    /// `host:poort` uit de URL, voor de korte weergave.
    fn host_poort(&self) -> &str {
        let u = self.url.split_once("://").map_or(self.url.as_str(), |(_, r)| r);
        u.split('/').next().unwrap_or(u)
    }

    /// Poort van de webapp (uit de URL, anders 8085).
    fn poort(&self) -> &str {
        self.host_poort().rsplit_once(':').map_or("8085", |(_, p)| p)
    }
}

/// IP-adres van de interface met de standaardroute. Een UDP-`connect` verstuurt niets; het kiest alleen de route.
fn eigen_ip() -> String {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

struct Fb {
    file: File,
    stride: usize,
    pixels: Vec<u16>,
    out: Vec<u8>,
}

impl Fb {
    fn open(dev: &Path) -> std::io::Result<Self> {
        let name = dev.file_name().and_then(|n| n.to_str()).unwrap_or("fb1");
        let stride: usize = std::fs::read_to_string(format!("/sys/class/graphics/{name}/stride"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or((W * 2) as usize);
        let file = OpenOptions::new().read(true).write(true).open(dev)?;
        Ok(Self {
            file,
            stride,
            pixels: vec![0; (W * H) as usize],
            out: vec![0; stride * H as usize],
        })
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let w = W as usize;
        for (y, row) in self.pixels.chunks_exact(w).enumerate() {
            let line = &mut self.out[y * self.stride..y * self.stride + w * 2];
            for (dst, px) in line.chunks_exact_mut(2).zip(row) {
                dst.copy_from_slice(&px.to_le_bytes());
            }
        }
        self.file.write_all_at(&self.out, 0)
    }
}

impl OriginDimensions for Fb {
    fn size(&self) -> Size {
        Size::new(W, H)
    }
}

impl DrawTarget for Fb {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(coord, color) in pixels {
            if coord.x >= 0 && coord.y >= 0 && (coord.x as u32) < W && (coord.y as u32) < H {
                let raw: RawU16 = color.into();
                self.pixels[(coord.y as u32 * W + coord.x as u32) as usize] = raw.into_inner();
            }
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Info {
    online: bool,
    version: String,
    hostname: String,
    clients: String,
    users: String,
    mem_avail_mb: u32,
    mem_total_mb: u32,
    uptime: String,
}

fn json_val(s: &str, key: &str) -> String {
    let pat = format!("\"{key}\":");
    let Some(i) = s.find(&pat) else { return "?".into() };
    let rest = s[i + pat.len()..].trim_start();
    if let Some(r) = rest.strip_prefix('"') {
        r.split('"').next().unwrap_or("?").to_string()
    } else {
        rest.split(|c: char| !c.is_ascii_digit() && c != '.')
            .next()
            .unwrap_or("?")
            .to_string()
    }
}

fn read_status() -> Info {
    let mut info = Info {
        version: "0.1.0".into(),
        hostname: "coremp135".into(),
        clients: "0".into(),
        users: "0".into(),
        ..Default::default()
    };
    if let Ok(mut s) = TcpStream::connect_timeout(&"127.0.0.1:8085".parse().unwrap(), Duration::from_secs(1)) {
        let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
        if s.write_all(b"GET /api/status HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n").is_ok() {
            let mut buf = String::new();
            let _ = s.read_to_string(&mut buf);
            if let Some((_, body)) = buf.split_once("\r\n\r\n") {
                info.online = true;
                info.version = json_val(body, "version");
                info.hostname = json_val(body, "hostname");
                info.clients = json_val(body, "clients");
                info.users = json_val(body, "users");
            }
        }
    }
    if let Ok(mem) = std::fs::read_to_string("/proc/meminfo") {
        for line in mem.lines() {
            let kb = || line.split_whitespace().nth(1).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) / 1024;
            if line.starts_with("MemTotal:") {
                info.mem_total_mb = kb();
            } else if line.starts_with("MemAvailable:") {
                info.mem_avail_mb = kb();
            }
        }
    }
    if let Ok(up) = std::fs::read_to_string("/proc/uptime") {
        let secs = up.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) as u64;
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        info.uptime = format!("{h}u {m}m");
    }
    info
}

fn card(fb: &mut Fb, x: i32, y: i32, w: u32, h: u32, accent: Rgb565) {
    let style = PrimitiveStyleBuilder::new()
        .fill_color(CARD)
        .stroke_color(BORDER)
        .stroke_width(1)
        .build();
    let _ = RoundedRectangle::with_equal_corners(Rectangle::new(Point::new(x, y), Size::new(w, h)), Size::new(6, 6))
        .into_styled(style)
        .draw(fb);
    let _ = Rectangle::new(Point::new(x + 1, y + 4), Size::new(3, h - 8))
        .into_styled(PrimitiveStyle::with_fill(accent))
        .draw(fb);
}

fn draw_header(fb: &mut Fb, info: &Info) {
    let _ = Rectangle::new(Point::new(0, 0), Size::new(W, 28))
        .into_styled(PrimitiveStyle::with_fill(CHROME))
        .draw(fb);
    let _ = Rectangle::new(Point::new(0, 27), Size::new(W, 1))
        .into_styled(PrimitiveStyle::with_fill(BORDER))
        .draw(fb);

    let s_white = MonoTextStyle::new(&FONT_9X15_BOLD, TEXT);
    let s_amber = MonoTextStyle::new(&FONT_9X15_BOLD, AMBER);
    let _ = Text::new("SKIRM", Point::new(10, 19), s_white).draw(fb);
    let _ = Text::new("TAK", Point::new(55, 19), s_amber).draw(fb);

    let dot = if info.online { GREEN } else { RED };
    let _ = Circle::new(Point::new(224, 10), 8)
        .into_styled(PrimitiveStyle::with_fill(dot))
        .draw(fb);
    let s_stat = MonoTextStyle::new(&FONT_6X13_BOLD, if info.online { GREEN } else { RED });
    let _ = Text::new(if info.online { "LIVE" } else { "OFFLINE" }, Point::new(236, 18), s_stat).draw(fb);
}

fn draw_nav(fb: &mut Fb, tab: usize) {
    let y = 198i32;
    let _ = Rectangle::new(Point::new(0, y), Size::new(W, 42))
        .into_styled(PrimitiveStyle::with_fill(CHROME))
        .draw(fb);
    let _ = Rectangle::new(Point::new(0, y), Size::new(W, 1))
        .into_styled(PrimitiveStyle::with_fill(BORDER))
        .draw(fb);

    let labels = ["STATUS", "QR", "POORT", "INFO"];
    for (i, lbl) in labels.iter().enumerate() {
        let x = (i as i32) * 80;
        let actief = i == tab;
        if actief {
            let _ = RoundedRectangle::with_equal_corners(
                Rectangle::new(Point::new(x + 4, y + 5), Size::new(72, 32)),
                Size::new(6, 6),
            )
            .into_styled(
                PrimitiveStyleBuilder::new()
                    .fill_color(AMBER_BG)
                    .stroke_color(AMBER)
                    .stroke_width(1)
                    .build(),
            )
            .draw(fb);
        }
        let s = MonoTextStyle::new(&FONT_6X13_BOLD, if actief { AMBER } else { MUTED });
        let _ = Text::with_alignment(lbl, Point::new(x + 40, y + 25), s, Alignment::Center).draw(fb);
    }
}

fn draw_status(fb: &mut Fb, info: &Info, net: &Netwerk) {
    let lbl = MonoTextStyle::new(&FONT_6X10, MUTED);
    let big = MonoTextStyle::new(&FONT_10X20, TEXT);
    let sm = MonoTextStyle::new(&FONT_6X13_BOLD, TEXT);
    let sm_m = MonoTextStyle::new(&FONT_6X10, MUTED);

    card(fb, 10, 38, 146, 72, GREEN);
    let _ = Text::new("VERBINDINGEN", Point::new(20, 54), lbl).draw(fb);
    let _ = Text::new(&info.clients, Point::new(20, 82), big).draw(fb);
    let _ = Text::new("CoT / ATAK online", Point::new(20, 100), sm_m).draw(fb);

    card(fb, 164, 38, 146, 72, BLUE);
    let _ = Text::new("SPELERS", Point::new(174, 54), lbl).draw(fb);
    let _ = Text::new(&info.users, Point::new(174, 82), big).draw(fb);
    let _ = Text::new("accounts actief", Point::new(174, 100), sm_m).draw(fb);

    card(fb, 10, 118, 300, 70, AMBER);
    let _ = Text::new("COREMP135 VELDNODE DEMO", Point::new(20, 134), lbl).draw(fb);
    let web = format!("Web: {}", net.url.trim_end_matches('/'));
    let _ = Text::new(&web, Point::new(20, 154), sm).draw(fb);
    let ram = format!("RAM vrij: {} / {} MB   Uptime: {}", info.mem_avail_mb, info.mem_total_mb, info.uptime);
    let _ = Text::new(&ram, Point::new(20, 174), sm_m).draw(fb);
}

fn draw_qr(fb: &mut Fb, net: &Netwerk) {
    let url = net.url.as_str();
    if let Ok(code) = QrCode::new(url.as_bytes()) {
        let n = code.width() as i32;
        let scale = (140 / (n + 4)).max(2);
        let size = (n + 4) * scale;
        let x0 = 16;
        let y0 = 36 + (152 - size) / 2;
        let _ = Rectangle::new(Point::new(x0, y0), Size::new(size as u32, size as u32))
            .into_styled(PrimitiveStyle::with_fill(Rgb565::WHITE))
            .draw(fb);
        let colors = code.to_colors();
        for y in 0..n {
            for x in 0..n {
                if colors[(y * n + x) as usize] == QrColor::Dark {
                    let _ = Rectangle::new(
                        Point::new(x0 + (x + 2) * scale, y0 + (y + 2) * scale),
                        Size::new(scale as u32, scale as u32),
                    )
                    .into_styled(PrimitiveStyle::with_fill(Rgb565::BLACK))
                    .draw(fb);
                }
            }
        }
    }
    let s_h = MonoTextStyle::new(&FONT_9X15_BOLD, AMBER);
    let s_t = MonoTextStyle::new(&FONT_6X13_BOLD, TEXT);
    let s_m = MonoTextStyle::new(&FONT_6X10, MUTED);
    let _ = Text::new("SCAN MIJ", Point::new(172, 62), s_h).draw(fb);
    let kop = format!("Webapp ({}):", net.adressen[0].0);
    let _ = Text::new(&kop, Point::new(172, 86), s_m).draw(fb);
    let _ = Text::new(net.host_poort(), Point::new(172, 102), s_t).draw(fb);
    let _ = Text::new("Login:", Point::new(172, 128), s_m).draw(fb);
    let _ = Text::new("demo / demo", Point::new(172, 144), s_t).draw(fb);
    if let Some((label, adres)) = net.adressen.get(1) {
        let _ = Text::new(&format!("{label}:"), Point::new(172, 168), s_m).draw(fb);
        let _ = Text::new(&format!("{adres}:{}", net.poort()), Point::new(172, 182), s_m).draw(fb);
    }
}

fn draw_poorten(fb: &mut Fb, net: &Netwerk) {
    card(fb, 10, 38, 300, 150, BLUE);
    let s_h = MonoTextStyle::new(&FONT_6X10, MUTED);
    let s_t = MonoTextStyle::new(&FONT_6X13_BOLD, TEXT);
    let s_a = MonoTextStyle::new(&FONT_6X13_BOLD, AMBER);
    let _ = Text::new("NETWERK & POORTEN", Point::new(20, 54), s_h).draw(fb);
    let webapp = format!(":{}  (HTTP)", net.poort());
    let vast = [
        ("Webapp", webapp.as_str()),
        ("CoT TLS", ":8089  (ATAK)"),
        ("Marti API", ":8443  (HTTPS)"),
        ("Enroll", ":8446  (certs)"),
        ("Mumble", ":64738 (spraak)"),
    ];
    let n = net.adressen.len();
    let rows = net.adressen.iter().map(|(k, v)| (k.as_str(), v.as_str())).chain(vast);
    for (i, (k, v)) in rows.enumerate() {
        let y = 74 + (i as i32) * 17;
        let _ = Text::new(k, Point::new(22, y), s_h).draw(fb);
        let _ = Text::new(v, Point::new(110, y), if i < n { s_a } else { s_t }).draw(fb);
    }
}

fn draw_info(fb: &mut Fb, info: &Info) {
    card(fb, 10, 38, 300, 150, GREEN);
    let s_h = MonoTextStyle::new(&FONT_6X10, MUTED);
    let s_t = MonoTextStyle::new(&FONT_6X13_BOLD, TEXT);
    let _ = Text::new("SYSTEEM & HARDWARE", Point::new(20, 54), s_h).draw(fb);
    let lines = [
        format!("SkirmTAK v{} (armv7l musl)", info.version),
        format!("Host: {}", info.hostname),
        format!("RAM vrij: {} / {} MB", info.mem_avail_mb, info.mem_total_mb),
        format!("Uptime: {}", info.uptime),
        "LCD: /dev/fb1 (ILI9342C 320x240)".into(),
        "Touch: EP0110M09 (/dev/input/event0)".into(),
        "Tik op een tab onderaan om te wisselen".into(),
    ];
    for (i, l) in lines.iter().enumerate() {
        let y = 76 + (i as i32) * 17;
        let _ = Text::new(l, Point::new(22, y), if i == 0 { s_t } else { s_h }).draw(fb);
    }
}

fn render(fb: &mut Fb, tab: usize, info: &Info, net: &Netwerk) {
    let _ = Rectangle::new(Point::new(0, 0), Size::new(W, H))
        .into_styled(PrimitiveStyle::with_fill(BG))
        .draw(fb);
    draw_header(fb, info);
    match tab {
        0 => draw_status(fb, info, net),
        1 => draw_qr(fb, net),
        2 => draw_poorten(fb, net),
        _ => draw_info(fb, info),
    }
    draw_nav(fb, tab);
    let _ = fb.flush();
}

const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const BTN_TOUCH: u16 = 0x14a;
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;
const EVENT_SIZE: usize = 2 * std::mem::size_of::<std::os::raw::c_long>() + 8;

fn spawn_touch(state: Arc<Mutex<(usize, bool)>>) {
    std::thread::spawn(move || loop {
        let Ok(mut f) = File::open("/dev/input/event0") else {
            std::thread::sleep(Duration::from_secs(5));
            continue;
        };
        let mut buf = [0u8; EVENT_SIZE];
        let (mut lx, mut ly) = (160i32, 120i32);
        let mut last = Instant::now() - Duration::from_secs(1);
        loop {
            if f.read_exact(&mut buf).is_err() {
                break;
            }
            let off = EVENT_SIZE - 8;
            let typ = u16::from_ne_bytes([buf[off], buf[off + 1]]);
            let code = u16::from_ne_bytes([buf[off + 2], buf[off + 3]]);
            let val = i32::from_ne_bytes([buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]]);
            if typ == EV_ABS {
                match code {
                    ABS_X | ABS_MT_POSITION_X => lx = val,
                    ABS_Y | ABS_MT_POSITION_Y => ly = val,
                    _ => {}
                }
            } else if typ == EV_KEY && code == BTN_TOUCH && val == 0 && last.elapsed() > Duration::from_millis(250) {
                last = Instant::now();
                let mut g = state.lock().unwrap();
                if ly >= 180 {
                    g.0 = (lx.clamp(0, 319) / 80) as usize;
                } else {
                    g.0 = (g.0 + 1) % 4;
                }
                g.1 = true;
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    });
}

fn main() {
    let net = Netwerk::uit_omgeving();
    let mut fb = Fb::open(Path::new("/dev/fb1")).expect("kan /dev/fb1 niet openen");
    let state = Arc::new(Mutex::new((0usize, true)));
    spawn_touch(state.clone());

    let mut last_poll = Instant::now() - Duration::from_secs(10);
    let mut info = read_status();
    let mut last_tab = 99usize;

    loop {
        let (tab, dirty) = {
            let mut g = state.lock().unwrap();
            let d = g.1;
            g.1 = false;
            (g.0, d)
        };
        let poll = last_poll.elapsed() >= Duration::from_secs(2);
        if poll {
            info = read_status();
            last_poll = Instant::now();
        }
        if dirty || poll || tab != last_tab {
            render(&mut fb, tab, &info, &net);
            last_tab = tab;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

#[cfg(test)]
mod tests {
    use super::Netwerk;

    #[test]
    fn host_en_poort_uit_url() {
        let n = Netwerk { url: "http://192.0.2.10:9000/".into(), adressen: vec![] };
        assert_eq!(n.host_poort(), "192.0.2.10:9000");
        assert_eq!(n.poort(), "9000");
        let n = Netwerk { url: "http://tak.example.org/".into(), adressen: vec![] };
        assert_eq!(n.host_poort(), "tak.example.org");
        assert_eq!(n.poort(), "8085");
    }
}

//! SkirmTAK — TAK-server in één binary voor ATAK, iTAK en WinTAK.
//!
//! Wat OpenTAKServer met Flask + RabbitMQ + PostgreSQL + nginx + losse processen doet, en FreeTAKServer
//! met zijn componenten, zit hier in één proces: CoT-routering (TCP/TLS), eigen CA met inschrijving én
//! intrekken, Marti-API (data packages, contacten, groepen), webapp (WebAssembly) met beheer en
//! commandopost, en een REST-API in FTS-stijl. Opslag in één SQLite-bestand.

mod ca;
mod config;
mod cot;
mod db;
mod evenement;
mod events;
mod federatie;
mod gast;
#[cfg(feature = "flows")]
mod flows;
mod hub;
mod ideeen;
mod ingest;
mod iroh_net;
mod marti;
mod mesh;
mod meshcore;
mod mqtt;
mod mumble;
mod package;
mod plugins;
mod pmr;
mod prik;
mod blok;
mod gpsd;
mod metrics;
mod profiel;
mod redqueen;
mod uitgang;
mod scripts;
mod sos;
mod mavlink;
mod stream;
mod takproto;
mod terug;
mod team;
mod tls;
mod update;
mod veldkit;
mod video;
mod web;
mod zenoh_bus;

use anyhow::Context;
use axum::Router;
use clap::{Parser, Subcommand};
use config::{enabled, Config, Paths};
use skirmtak_api::i18n::vertaalf;
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt;

pub struct App {
    pub cfg: Config,
    pub cfg_path: PathBuf,
    pub db: db::Db,
    pub ca: ca::Ca,
    pub hub: Arc<hub::Hub>,
    pub started: String,
    pub restart_needed: AtomicBool,
    pub restart: Notify,
    pub pmr: Arc<pmr::Pmr>,
    pub mesh: Arc<mesh::Mesh>,
    pub meshcore: Vec<meshcore::Gateway>,
    pub kaarten: Arc<veldkit::Kaarten>,
    /// Ingebouwde Mumble-server (spraak), als die aan staat.
    pub mumble: Option<Arc<mumble::Mumble>>,
    /// Eenmalige code voor de installatiewizard (alleen zolang er geen beheerder is).
    pub setup_code: String,
    /// Events voor koppelingen (SSE, webhooks, MQTT).
    pub events: Arc<events::Events>,
    /// Ingebouwde MQTT-broker.
    pub mqtt: Arc<mqtt::Broker>,
    /// Geblokkeerde telefoons (uid).
    pub blok: blok::Blokkades,
    /// Wanneer een telefoon (uid) voor het laatst een welkomstbericht kreeg.
    pub welkom_gehad: std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
    /// Evenementmodus regels per teamserver-koppeling en kanten.
    pub evenement: evenement::EvenementRegels,
    /// Tijdelijke gast-uitnodigingen (QR bij de poort, F8).
    pub gasten: gast::GastBeheer,
    /// Live variabelen voor Wallboard, Flows en scripts (`POST /api/ingest/{key}`).
    pub ingest: ingest::IngestStore,
    /// Gedeeld shutdown-signaal voor achtergrondtaken (`true` = netjes stoppen).
    pub shutdown: tokio::sync::watch::Sender<bool>,
}

#[derive(Parser)]
#[command(name = "skirmtak", version, about = "TAK server in a single binary (ATAK, iTAK, WinTAK)")]
struct Cli {
    /// Config file.
    #[arg(short, long, env = "SKIRMTAK_CONFIG", default_value = "skirmtak.toml")]
    config: PathBuf,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start the server (default).
    Serve,
    /// Create a config file with default values.
    Init {
        #[arg(long)]
        hostname: Option<String>,
    },
    /// Manage users.
    #[command(subcommand)]
    User(UserCmd),
    /// Manage certificates.
    #[command(subcommand)]
    Cert(CertCmd),
    /// Create an API token (for the REST API / integrations).
    Token { name: String },
    /// Map packages (ATAK data packages per field).
    #[command(subcommand, visible_alias = "map")]
    Kaart(KaartCmd),
}

#[derive(Subcommand)]
enum KaartCmd {
    /// List fields that have a map package.
    #[command(visible_alias = "list")]
    Lijst,
    /// Build a data package (.zip, open it in ATAK).
    #[command(visible_alias = "package")]
    Pakket {
        slug: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// First download the offline aerial imagery (PDOK 8 cm) if it isn't there yet.
        #[arg(long)]
        luchtfoto: bool,
    },
}

#[derive(Subcommand)]
enum UserCmd {
    /// Add a user (password is prompted for or taken from --password / SKIRMTAK_PASSWORD).
    Add {
        username: String,
        /// user, admin or viewer (read-only access to the web app; also accepted as "kijker")
        #[arg(long, default_value = "user")]
        role: String,
        /// Groups, comma-separated (empty = __ANON__, * = all).
        #[arg(long, default_value = "")]
        groups: String,
        #[arg(long)]
        password: Option<String>,
    },
    /// List users.
    List,
    /// Change a user's password.
    Passwd {
        username: String,
        #[arg(long)]
        password: Option<String>,
    },
    /// Delete a user (revokes their certificates).
    Del { username: String },
    /// Rename a user (certificates, devices and team data move along).
    Rename { username: String, nieuw: String },
}

#[derive(Subcommand)]
enum CertCmd {
    /// List issued certificates.
    List,
    /// Revoke a certificate by serial number.
    Revoke { serial: String },
    /// Connection data package (.zip for ATAK) with a new client certificate.
    Package {
        username: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
}

fn password_arg(p: Option<String>) -> anyhow::Result<String> {
    if let Some(p) = p {
        return Ok(p);
    }
    if let Ok(p) = std::env::var("SKIRMTAK_PASSWORD") {
        return Ok(p);
    }
    eprint!("Password: ");
    let mut s = String::new();
    std::io::stdin().read_line(&mut s)?;
    Ok(s.trim().to_string())
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "skirmtak=info,warn".into()))
        .init();
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cli = Cli::parse();

    if let Some(Cmd::Init { hostname }) = &cli.cmd {
        if cli.config.exists() {
            anyhow::bail!("{} already exists", cli.config.display());
        }
        let mut cfg = Config::default();
        if let Some(h) = hostname {
            cfg.hostname = h.clone();
        }
        config::save(&cli.config, &cfg)?;
        println!("created {}", cli.config.display());
        return Ok(());
    }

    let cfg = config::load(&cli.config)?;
    std::fs::create_dir_all(&cfg.data_dir).with_context(|| format!("data directory {}", cfg.data_dir.display()))?;
    let db = db::Db::open(&cfg.db_path())?;

    let r = match cli.cmd {
        None | Some(Cmd::Serve) => serve(cfg, cli.config, db),
        Some(Cmd::Init { .. }) => unreachable!(),
        Some(Cmd::User(u)) => {
            match u {
                UserCmd::Add { username, role, groups, password } => {
                    let pw = password_arg(password)?;
                    let groups: Vec<String> = groups.split(',').map(str::trim).filter(|g| !g.is_empty()).map(str::to_string).collect();
                    db.add_user(&username, &pw, &role, &groups)?;
                    println!("user {username} ({role}) created");
                }
                UserCmd::List => {
                    for u in db.users() {
                        println!("{:<20} {:<6} {:<5} {}", u.username, u.role, if u.active { "on" } else { "off" }, u.groups.join(","));
                    }
                }
                UserCmd::Passwd { username, password } => {
                    db.set_password(&username, &password_arg(password)?)?;
                    println!("password for {username} changed");
                }
                UserCmd::Rename { username, nieuw } => {
                    db.rename_user(&username, &nieuw)?;
                    println!("{username} renamed to {nieuw} (restart the server if it is running)");
                }
                UserCmd::Del { username } => {
                    db.delete_user(&username)?;
                    println!("{username} deleted, certificates revoked");
                }
            }
            Ok(())
        }
        Some(Cmd::Cert(c)) => {
            match c {
                CertCmd::List => {
                    for c in db.certs(None) {
                        println!("{} {:<16} {} to {} {}", c.serial, c.username, c.issued, c.expires, c.revoked.map(|r| format!("REVOKED {r}")).unwrap_or_default());
                    }
                }
                CertCmd::Revoke { serial } => {
                    if db.revoke_cert(&serial)? {
                        println!("revoked (a running server rejects it on the next connection)");
                    } else {
                        anyhow::bail!("unknown or already revoked");
                    }
                }
                CertCmd::Package { username, out } => {
                    let app = make_app(cfg, cli.config, db, false)?;
                    if app.db.user(&username).is_none() {
                        anyhow::bail!("unknown user {username}");
                    }
                    let z = package::connection_package(&app, &username)?;
                    let out = out.unwrap_or_else(|| PathBuf::from(format!("skirmtak-{username}.zip")));
                    std::fs::write(&out, z)?;
                    println!("wrote {}", out.display());
                }
            }
            Ok(())
        }
        Some(Cmd::Token { name }) => {
            println!("{}", db.new_api_token(&name)?);
            Ok(())
        }
        Some(Cmd::Kaart(k)) => {
            let kaarten = veldkit::Kaarten::new(&cfg.data_dir, cfg.en());
            match k {
                KaartCmd::Lijst => {
                    for k in kaarten.overzicht(|_| None) {
                        println!(
                            "{:<32} {:<45} {}{}",
                            k.slug,
                            k.naam,
                            if k.volledig { format!("field kit, {} objects", k.objecten) } else { "basic".into() },
                            if k.luchtfoto.aanwezig { format!(", aerial imagery {} MB", k.luchtfoto.bytes >> 20) } else { String::new() }
                        );
                    }
                }
                KaartCmd::Pakket { slug, out, luchtfoto } => {
                    if luchtfoto && !kaarten.mbtiles_pad(&slug).exists() {
                        eprintln!("downloading aerial imagery…");
                        kaarten.luchtfoto_nu(&slug)?;
                    }
                    let (naam, zip) = kaarten.pakket(&slug)?;
                    let out = out.unwrap_or_else(|| PathBuf::from(naam));
                    std::fs::write(&out, &zip)?;
                    println!("{} ({} kB)", out.display(), zip.len() / 1024);
                }
            }
            Ok(())
        }
    };
    r.map_err(cli_fout)
}

/// De CLI is Engels: Nederlandse foutmeldingen uit `db.rs`/`veldkit.rs` (sleutels van de vertaaltabel) vertalen.
fn cli_fout(e: anyhow::Error) -> anyhow::Error {
    let tekst = e.to_string();
    if let Some(veld) = tekst.strip_prefix("onbekend veld ") {
        return anyhow::anyhow!(vertaalf(true, "onbekend veld {}", &[&veld]));
    }
    match skirmtak_api::i18n::vertaal_tekst(true, &tekst) {
        Some(en) => anyhow::anyhow!(en),
        None => e,
    }
}

fn make_app(cfg: Config, cfg_path: PathBuf, db: db::Db, with_store: bool) -> anyhow::Result<Arc<App>> {
    let ca = ca::Ca::load_or_create(&cfg)?;
    let store = (with_store && cfg.cot.history_days > 0).then(|| hub::spawn_store(db.clone()));
    let hub = hub::Hub::new(db.clone(), store, cfg.cot.replay_on_connect);
    let cfg_clone = cfg.clone();
    let setup_code = setup_code(&cfg, &db);
    // bij een audiobron (één portofoon) staat het kanaal in `channels`
    let pmr_kanalen: Vec<u8> = match (&cfg.pmr.enabled, cfg.pmr.channels.is_empty()) {
        (false, _) => vec![],
        (true, true) => (1..=16).collect(),
        (true, false) => cfg.pmr.channels.clone(),
    };
    let mumble = (cfg.mumble.enabled && enabled(&cfg.mumble.listen).is_some())
        .then(|| {
            // zenden: wie in Mumble in het PMR-kanaal praat, gaat de portofoon in
            let zend = (cfg.pmr.enabled && !cfg.pmr.tx.trim().is_empty() && cfg.pmr.channels.len() == 1).then(|| cfg.pmr.channels[0]);
            mumble::Mumble::met_zender(cfg.mumble.clone(), db.clone(), &pmr_kanalen, zend, cfg.en())
        });
    db.met(|c| c.execute_batch(team::SCHEMA))?;
    db.met(|c| c.execute_batch(prik::SCHEMA))?;
    db.met(|c| c.execute_batch(profiel::SCHEMA))?;
    db.met(|c| c.execute_batch(blok::SCHEMA))?;
    let blok = blok::Blokkades::laad(&db);
    Ok(Arc::new(App {
        cfg,
        cfg_path,
        db,
        ca,
        hub,
        started: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        restart_needed: AtomicBool::new(false),
        restart: Notify::new(),
        pmr: pmr::Pmr::new(&cfg_clone),
        mesh: mesh::Mesh::new(&cfg_clone.meshtastic, &cfg_clone.data_dir, cfg_clone.en()),
        meshcore: meshcore::gateways(&cfg_clone.meshcore)?,
        kaarten: veldkit::Kaarten::new(&cfg_clone.data_dir, cfg_clone.en()),
        mumble,
        setup_code,
        events: events::Events::new(&cfg_clone.hostname),
        mqtt: mqtt::Broker::new(&cfg_clone.mqtt),
        blok,
        welkom_gehad: Default::default(),
        evenement: Default::default(),
        gasten: Default::default(),
        ingest: Default::default(),
        shutdown: tokio::sync::watch::channel(false).0,
    }))
}

/// Installatiecode: willekeurig, in het log en in `data/installatiecode`, alleen zolang er geen beheerder is.
fn setup_code(cfg: &Config, db: &db::Db) -> String {
    let path = cfg.data_dir.join("installatiecode");
    if db.users().iter().any(|u| u.is_admin()) {
        let _ = std::fs::remove_file(&path);
        return String::new();
    }
    let code = std::fs::read_to_string(&path).ok().map(|s| s.trim().to_string()).filter(|s| s.len() >= 6).unwrap_or_else(|| {
        use rand::Rng;
        let c: String = (0..6).map(|_| char::from(b'0' + rand::thread_rng().gen_range(0..10))).collect();
        let _ = std::fs::write(&path, &c);
        c
    });
    code
}

fn serve(cfg: Config, cfg_path: PathBuf, db: db::Db) -> anyhow::Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let restart = rt.block_on(async move {
        db.reset_connected();
        let app = make_app(cfg, cfg_path, db, true)?;
        if !app.setup_code.is_empty() {
            tracing::warn!(
                "no admin yet: open the web app (port {}) and complete the setup with code {}  (or: `skirmtak user add <name> --role admin`)",
                app.cfg.listen.web, app.setup_code
            );
        }
        let posities = hub::spawn_posities(app.hub.clone(), app.shutdown.subscribe());
        #[cfg(feature = "flows")]
        let flows_stop = tokio_util::sync::CancellationToken::new();
        pmr::spawn(app.clone());
        video::spawn(app.clone());
        federatie::spawn(app.clone());
        mavlink::spawn_if_configured(app.clone());
        events::spawn(app.clone());
        #[cfg(feature = "rhai")]
        scripts::start(app.clone()).await?;
        mqtt::spawn(app.clone());
        iroh_net::spawn_if_enabled(app.cfg.data_dir.clone(), app.shutdown.subscribe());
        zenoh_bus::spawn_if_enabled(app.mqtt.prefix().to_string(), app.shutdown.subscribe());
        app.mesh.spawn(app.hub.clone(), app.mqtt.clone());
        let mut tasks = tokio::task::JoinSet::new();
        let l = app.cfg.listen.clone();
        if let Some(a) = enabled(&l.cot_tcp) {
            tasks.spawn(stream::serve_tcp(app.clone(), a.to_string()));
        }
        if let Some(a) = enabled(&l.cot_tls) {
            tasks.spawn(stream::serve_tls(app.clone(), a.to_string()));
        }
        if let Some(a) = enabled(&l.marti) {
            let tls = tls::server_config(&app.ca, true, true)?;
            tasks.spawn(serve_https(app.clone(), a.to_string(), tls, marti::marti_router(app.clone()), true));
        }
        if let Some(a) = enabled(&l.enroll) {
            let tls = tls::enroll_config(&app.ca, &app.cfg)?;
            tasks.spawn(serve_https(app.clone(), a.to_string(), tls, marti::enroll_router(app.clone()), false));
        }
        if let Some(a) = enabled(&l.web) {
            #[allow(unused_mut)]
            let mut r = web::router(app.clone());
            #[cfg(feature = "flows")]
            match flows::start(app.clone(), flows_stop.clone()).await {
                Ok(Some(f)) => r = r.merge(f.router),
                Ok(None) => {}
                // the TAK server keeps running without flows
                Err(e) => tracing::error!("flows: not started: {e:#}"),
            }
            let a = a.to_string();
            tasks.spawn(async move {
                let l = TcpListener::bind(&a).await.with_context(|| format!("web {a}"))?;
                tracing::info!("web app on http://{a}");
                axum::serve(l, r).await?;
                Ok(())
            });
        }
        if let Some(m) = &app.mumble {
            let tls = tls::mumble_config(&app.ca, &app.cfg)?;
            tasks.spawn(m.clone().serve(app.cfg.mumble.listen.clone(), tls));
            tokio::spawn(m.clone().pmr_brug(app.pmr.audio.subscribe()));
            if let Some(rx) = m.zend_ontvanger() {
                pmr::spawn_zender(app.clone(), rx);
            }
        }
        tasks.spawn(housekeeping(app.clone()));
        tokio::spawn(team::achtergrond(app.clone()));
        if app.cfg.gpsd.enabled {
            tokio::spawn(gpsd::run(app.clone()));
        }
        tracing::info!("SkirmTAK {} running as {}", env!("CARGO_PKG_VERSION"), app.cfg.hostname);

        let restart = tokio::select! {
            r = tasks.join_next() => {
                match r {
                    Some(Ok(Err(e))) => return Err(e),
                    Some(Err(e)) => return Err(e.into()),
                    _ => false,
                }
            }
            _ = tokio::signal::ctrl_c() => false,
            _ = app.restart.notified() => true,
        };
        // Netjes stoppen: eerst signaleren, dan maximaal 3 s wachten tot laatste posities en de
        // CoT-historie zijn weggeschreven, pas daarna de rest afbreken.
        let _ = app.shutdown.send(true);
        #[cfg(feature = "flows")]
        flows_stop.cancel();
        let historie = async {
            if let Some(s) = &app.hub.store {
                s.wacht_leeg().await;
            }
        };
        if tokio::time::timeout(std::time::Duration::from_secs(3), async { tokio::join!(posities, historie) }).await.is_err() {
            tracing::warn!("shutdown: not everything was written within 3 s");
        }
        tasks.abort_all();
        Ok::<bool, anyhow::Error>(restart)
    })?;
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    if restart {
        restart_self()?;
    }
    Ok(())
}

/// Zichzelf opnieuw starten met dezelfde argumenten (sockets sluiten bij exec).
fn restart_self() -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    tracing::warn!("restarting: {} {:?}", exe.display(), args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = std::process::Command::new(exe).args(args).exec();
        Err(e.into())
    }
    #[cfg(not(unix))]
    {
        std::process::Command::new(exe).args(args).spawn()?;
        Ok(())
    }
}

/// HTTPS met (optioneel) clientcertificaat; de gebruiker uit het certificaat gaat als `Peer` mee.
async fn serve_https(app: Arc<App>, addr: String, tls: Arc<rustls::ServerConfig>, router: Router, need_cert: bool) -> anyhow::Result<()> {
    let acceptor = TlsAcceptor::from(tls);
    let l = TcpListener::bind(&addr).await.with_context(|| format!("https {addr}"))?;
    tracing::info!("HTTPS on {addr} ({})", if need_cert { "client certificate" } else { "enrollment" });
    loop {
        let (sock, peer) = l.accept().await?;
        let (acceptor, router, app) = (acceptor.clone(), router.clone(), app.clone());
        tokio::spawn(async move {
            let Ok(Ok(tls)) = tokio::time::timeout(std::time::Duration::from_secs(15), acceptor.accept(sock)).await else {
                return;
            };
            let user = if need_cert {
                match tls::user_for_cert(&app.db, tls.get_ref().1.peer_certificates()) {
                    Some(u) => Some(u),
                    None => return,
                }
            } else {
                None
            };
            let p = marti::Peer { user };
            let svc = hyper::service::service_fn(move |mut req: hyper::Request<hyper::body::Incoming>| {
                // Marti-verzoeken van telefoons loggen (handig bij "ik zie niets in ATAK")
                let wie = p.user.clone().unwrap_or_else(|| "-".into());
                let pad = req.uri().path_and_query().map(|x| x.to_string()).unwrap_or_default();
                let methode = req.method().clone();
                req.extensions_mut().insert(p.clone());
                let f = router.clone().oneshot(req.map(axum::body::Body::new));
                async move {
                    let r = f.await;
                    if let Ok(res) = &r {
                        if pad.starts_with("/Marti") {
                            tracing::info!("marti {wie} {methode} {pad} → {}", res.status().as_u16());
                        }
                    }
                    r
                }
            });
            if let Err(e) = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                .serve_connection(TokioIo::new(tls), svc)
                .await
            {
                tracing::debug!("https {peer}: {e}");
            }
        });
    }
}

/// Elk uur: oude CoT-geschiedenis opruimen.
async fn housekeeping(app: Arc<App>) -> anyhow::Result<()> {
    let mut t = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        t.tick().await;
        let days = app.cfg.cot.history_days;
        if days > 0 {
            let db = app.db.clone();
            let n = tokio::task::spawn_blocking(move || db.prune_cots(days)).await.unwrap_or(0);
            if n > 0 {
                tracing::info!("pruned {n} old CoT messages");
            }
        }
        if app.cfg.pmr.enabled && app.cfg.pmr.keep_days > 0 {
            let n = pmr::prune(&app.pmr.dir, app.cfg.pmr.keep_days);
            if n > 0 {
                tracing::info!("pruned {n} old PMR recordings");
            }
        }
    }
}

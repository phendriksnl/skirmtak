//! CoT-verbindingen van telefoons: TCP (8088, anoniem of `<auth>`-login) en TLS met clientcertificaat (8089).

use crate::cot::{self, Auth, Event, Frame, Splitter};
use crate::hub::{Envelope, Hub};
use crate::takproto;
use crate::App;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;

/// Zonder verkeer (ATAK pingt elke ~15 s) na deze tijd verbreken.
const IDLE: Duration = Duration::from_secs(120);

pub async fn serve_tcp(app: Arc<App>, addr: String) -> anyhow::Result<()> {
    let l = TcpListener::bind(&addr).await?;
    tracing::info!("CoT TCP on {addr} (no TLS)");
    loop {
        let (sock, peer) = l.accept().await?;
        let _ = sock.set_nodelay(true);
        let app = app.clone();
        tokio::spawn(async move {
            handle(app, sock, peer, "tcp", None).await;
        });
    }
}

pub async fn serve_tls(app: Arc<App>, addr: String) -> anyhow::Result<()> {
    let acceptor = TlsAcceptor::from(crate::tls::server_config(&app.ca, true, false)?);
    let l = TcpListener::bind(&addr).await?;
    tracing::info!("CoT TLS on {addr} (client certificate required)");
    loop {
        let (sock, peer) = l.accept().await?;
        let _ = sock.set_nodelay(true);
        let (app, acceptor) = (app.clone(), acceptor.clone());
        tokio::spawn(async move {
            let tls = match tokio::time::timeout(Duration::from_secs(15), acceptor.accept(sock)).await {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => return tracing::debug!("TLS {peer}: {e}"),
                Err(_) => return tracing::debug!("TLS {peer}: handshake timed out"),
            };
            let user = crate::tls::user_for_cert(&app.db, tls.get_ref().1.peer_certificates());
            let Some(user) = user else { return };
            if let Some(gw) = app.meshcore.iter().find(|g| g.matches(&user)) {
                if let Some(account) = app.db.user(&user).filter(|u| gw.accepts(u)) {
                    gw.receive(&app, tls, peer, account).await;
                }
                return;
            }
            handle(app, tls, peer, "tls", Some(user)).await;
        });
    }
}

async fn handle<S>(app: Arc<App>, stream: S, peer: SocketAddr, transport: &str, user: Option<String>)
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let groups = user.as_deref().and_then(|u| app.db.user(u)).map(|u| u.groups).unwrap_or_default();
    let hub: &Arc<Hub> = &app.hub;
    let (id, mut rx) = hub.register(peer, transport, user.clone(), groups);
    if transport == "tls" && app.cfg.cot.replay_on_connect {
        for gw in &app.meshcore {
            gw.replay(hub, id);
        }
    }
    tracing::info!("connection {id} from {peer} ({transport}, {})", user.as_deref().unwrap_or("anonymous"));
    let (mut rd, mut wr) = tokio::io::split(stream);

    // Stuurberichten van deze verbinding zelf (protocol-onderhandeling): altijd als XML, `true` = daarna protobuf.
    // Begrensd: hooguit een paar per verbinding; een client die blijft onderhandelen krijgt geen extra antwoorden.
    let (ctl_tx, mut ctl_rx) = mpsc::channel::<(String, bool)>(8);
    let mut writer = tokio::spawn(async move {
        let mut proto = false;
        loop {
            let ok = tokio::select! {
                biased;
                c = ctl_rx.recv() => match c {
                    Some((xml, schakel)) => {
                        let ok = wr.write_all(xml.as_bytes()).await.is_ok();
                        proto |= schakel;
                        ok
                    }
                    None => false,
                },
                m = rx.recv() => match m {
                    Some(xml) if proto => match takproto::naar_proto(&xml) {
                        Some(b) => wr.write_all(&b).await.is_ok(),
                        None => true,
                    },
                    Some(xml) => wr.write_all(xml.as_bytes()).await.is_ok(),
                    None => false,
                },
            };
            if !ok {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });

    let mut rq = crate::redqueen::Session::new(&app.cfg.data_dir, transport, user.as_deref());
    let mut user = user;
    let mut split = Splitter::default();
    let mut lezer = takproto::Lezer::default();
    let mut proto = false;
    let protobuf = app.cfg.cot.protobuf;
    let requires_auth = app.cfg.cot.tcp_requires_auth;
    // TLS: meteen aanbieden. TCP: na het eerste bericht (een eventuele <auth> moet eerst, in XML).
    let mut aangeboden = false;
    let mut welkom = false;
    if protobuf && transport == "tls" {
        let _ = ctl_tx.try_send((takproto::aankondiging(), false));
        aangeboden = true;
    }
    let mut buf = vec![0u8; 64 * 1024];
    let max = app.cfg.cot.max_message;
    'lees: loop {
        let n = tokio::select! {
            r = tokio::time::timeout(IDLE, rd.read(&mut buf)) => match r {
                Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
                Ok(Ok(n)) => n,
            },
            // schrijfkant klaar: uit de hub gegooid (achterstand, ingetrokken, verbroken door beheer)
            _ = &mut writer => break,
        };
        if proto {
            lezer.push(&buf[..n]);
        } else {
            split.push(&buf[..n]);
            if split.buffered() > max {
                tracing::warn!("connection {id}: message larger than {max} bytes, disconnecting");
                break;
            }
            while let Some(frame) = split.next_frame() {
                match frame {
                    Frame::Auth(x) => {
                        let Some(a) = Auth::parse(&x) else { continue };
                        if user.is_some() {
                            continue; // al bekend via certificaat
                        }
                        match app.db.verify_los(&a.username, &a.password, false).await.filter(|u| !u.is_viewer()) {
                            Some(u) => {
                                if app.meshcore.iter().any(|g| g.matches(&u.username)) {
                                    tracing::warn!("MeshCore gateway {} must use TLS with a client certificate", u.username);
                                    break 'lees; // gateways vereisen een clientcertificaat
                                }
                                tracing::info!("connection {id}: logged in as {}", u.username);
                                hub.set_user(id, &u.username, u.groups);
                                user = Some(u.username);
                            }
                            None => {
                                tracing::warn!("connection {id}: login {} rejected", a.username);
                                if requires_auth {
                                    break 'lees;
                                }
                            }
                        }
                    }
                    Frame::Event(x) => {
                        if user.is_none() && requires_auth {
                            continue;
                        }
                        if x.contains("t-x-takp-") {
                            let Some(ev) = Event::parse(&x) else { continue };
                            if ev.cot_type == "t-x-takp-q" {
                                let ja = protobuf && takproto::verzoek(&x) == Some(1);
                                let _ = ctl_tx.try_send((takproto::antwoord(&ev.uid, ja), ja));
                                if ja {
                                    tracing::info!("connection {id}: TAK Protocol v1 (protobuf)");
                                    proto = true;
                                    lezer.push(&split.rest());
                                    break;
                                }
                            }
                            continue; // onderhandeling is per verbinding, nooit doorsturen
                        }
                        if !verwerk(&app, id, &user, x, &mut welkom, &mut rq) {
                            break 'lees;
                        }
                    }
                }
            }
            if protobuf && !aangeboden && !proto && (user.is_some() || !requires_auth) {
                let _ = ctl_tx.try_send((takproto::aankondiging(), false));
                aangeboden = true;
            }
        }
        if proto {
            loop {
                match lezer.volgende(max) {
                    Ok(Some(m)) => {
                        if let Some(x) = takproto::naar_xml(&m) {
                            if !x.contains("t-x-takp-") && !verwerk(&app, id, &user, x, &mut welkom, &mut rq) {
                                break 'lees;
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        tracing::warn!("connection {id}: invalid protobuf message ({e:?}), disconnecting");
                        break 'lees;
                    }
                }
            }
        }
    }
    hub.unregister(id);
    writer.abort();
    tracing::info!("connection {id} closed");
}

/// Eén binnengekomen CoT-bericht (XML) afhandelen. `false` = verbinding sluiten (geblokkeerde telefoon).
fn verwerk(app: &App, id: u64, user: &Option<String>, x: String, welkom: &mut bool, rq: &mut crate::redqueen::Session) -> bool {
    let Some(ev) = Event::parse(&x) else {
        tracing::debug!("connection {id}: invalid CoT");
        return true;
    };
    if ev.is_ping() {
        app.hub.send_to(id, cot::pong(&ev.uid).into());
        return true;
    }
    if ev.cot_type.starts_with("a-") && ev.chat.is_none() {
        if app.blok.is(&ev.uid) {
            tracing::warn!("connection {id}: device {} is blocked, disconnecting", ev.uid);
            return false;
        }
        if !*welkom {
            *welkom = true;
            welkom_sturen(app, id, &ev);
        }
    }
    if rq.handle(app, id, &ev) {
        return true;
    }
    let groups = app.hub.client(id).map(|c| c.groups).unwrap_or_default();
    app.hub.publish(Envelope { from: Some(id), sender: user.clone(), groups, event: ev, xml: x.into() });
    true
}

/// Welkomstbericht voor iedereen (`*`) en per groep, hoogstens één keer per 12 uur per telefoon.
fn welkom_sturen(app: &App, id: u64, ev: &Event) {
    if app.cfg.welkom.is_empty() {
        return;
    }
    let groepen = app.hub.client(id).map(|c| c.groups).unwrap_or_default();
    let tekst: Vec<&str> = app
        .cfg
        .welkom
        .iter()
        .filter(|(g, t)| !t.trim().is_empty() && (g.as_str() == "*" || groepen.iter().any(|x| x == *g)))
        .map(|(_, t)| t.trim())
        .collect();
    if tekst.is_empty() {
        return;
    }
    {
        let mut gehad = app.welkom_gehad.lock().unwrap();
        if gehad.get(&ev.uid).is_some_and(|t| t.elapsed() < Duration::from_secs(12 * 3600)) {
            return;
        }
        gehad.insert(ev.uid.clone(), std::time::Instant::now());
    }
    let cs = ev.callsign.clone().unwrap_or_else(|| ev.uid.clone());
    tracing::info!("welcome message sent to {cs}");
    app.hub.send_to(id, cot::chat(crate::web::HQ_UID, "HQ", &cs, &ev.uid, &tekst.join("\n")).into());
}

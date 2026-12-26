use crate::*;
use if_addrs::{IfAddr, Ifv4Addr};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::time::Instant;

pub const PORT: u16 = 47832;
const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 48, 32);
// Wire identifiers and certificate names are fixed for v1 peers.
const SERVICE: &str = "orbit-lan-v1";
const DNS: &str = "orbit.local";
pub struct Identity {
    pub cert: String,
    pub server: Arc<ServerConfig>,
}
#[derive(Serialize, Deserialize)]
struct KeyPair {
    cert: String,
    key: String,
}
pub fn identity(home: &Path) -> io::Result<Identity> {
    let path = home.join("device.json");
    let pair: KeyPair = if path.try_exists()? {
        load(&path)?
    } else {
        let k = rcgen::generate_simple_self_signed(vec![DNS.into()]).map_err(io::Error::other)?;
        let p = KeyPair {
            cert: BASE64.encode(k.cert.der()),
            key: BASE64.encode(k.key_pair.serialize_der()),
        };
        save(&path, &p)?;
        p
    };
    let key = PrivatePkcs8KeyDer::from(BASE64.decode(pair.key).map_err(io::Error::other)?);
    let cert = CertificateDer::from(BASE64.decode(&pair.cert).map_err(io::Error::other)?);
    let server =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(io::Error::other)?
            .with_no_client_auth()
            .with_single_cert(vec![cert], key.into())
            .map_err(io::Error::other)?;
    Ok(Identity {
        cert: pair.cert,
        server: Arc::new(server),
    })
}

fn configure(t: &TcpStream) -> io::Result<()> {
    t.set_nonblocking(false)?;
    t.set_nodelay(true)?;
    t.set_read_timeout(Some(Duration::from_secs(25)))?;
    t.set_write_timeout(Some(Duration::from_secs(25)))
}

pub type Client = StreamOwned<ClientConnection, TcpStream>;
pub type Server = StreamOwned<ServerConnection, TcpStream>;
pub fn connect(peer: &Peer) -> io::Result<Client> {
    if !local(*peer.addr.ip()) {
        return Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "Устройство вне локальной сети",
        ));
    }
    let mut socket = TcpStream::connect_timeout(&peer.addr.into(), Duration::from_secs(4))?;
    configure(&socket)?;
    let cert = CertificateDer::from(BASE64.decode(&peer.cert).map_err(io::Error::other)?);
    let mut roots = RootCertStore::empty();
    roots.add(cert.clone()).map_err(io::Error::other)?;
    let config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(io::Error::other)?
            .with_root_certificates(roots)
            .with_no_client_auth();
    let mut session = ClientConnection::new(Arc::new(config), DNS.try_into().unwrap())
        .map_err(io::Error::other)?;
    session.complete_io(&mut socket)?;
    if session.peer_certificates().and_then(|v| v.first()) != Some(&cert) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Сертификат компьютера изменился",
        ));
    }
    Ok(StreamOwned::new(session, socket))
}

pub fn listen(app: Arc<App>, listener: TcpListener) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    thread::spawn(move || {
        while !app.stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((socket, SocketAddr::V4(addr)))
                    if app.online.load(Ordering::Relaxed)
                        && local(*addr.ip())
                        && app.sessions.load(Ordering::Relaxed) < 12 =>
                {
                    let app = app.clone();
                    app.sessions.fetch_add(1, Ordering::Relaxed);
                    thread::spawn(move || {
                        if configure(&socket).is_ok()
                            && let Ok(tls) = ServerConnection::new(app.identity.server.clone())
                        {
                            let mut stream = StreamOwned::new(tls, socket);
                            let _ = transfer::receive(&app, &mut stream);
                        }
                        app.sessions.fetch_sub(1, Ordering::Relaxed);
                    });
                }
                _ => thread::sleep(Duration::from_millis(50)),
            }
        }
    });
    Ok(())
}

pub fn interfaces() -> Vec<Ifv4Addr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.is_oper_up() && !i.is_loopback())
        .filter_map(|i| match i.addr {
            IfAddr::V4(v) if v.ip.is_private() || v.ip.is_link_local() => Some(v),
            _ => None,
        })
        .collect()
}
fn on_net(ip: Ipv4Addr, adapters: &[Ifv4Addr]) -> bool {
    ip.is_loopback()
        || (ip.is_private() || ip.is_link_local())
            && adapters.iter().any(|a| {
                let mask = u32::from(a.netmask);
                mask != 0 && u32::from(ip) & mask == u32::from(a.ip) & mask
            })
}
pub fn local(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || on_net(ip, &interfaces())
}

#[derive(Serialize, Deserialize)]
struct Beacon {
    service: String,
    name: String,
    avatar: String,
    cert: String,
    port: u16,
    ask: bool,
}

pub(crate) fn beacon(app: &App, ask: bool) -> Vec<u8> {
    let db = app.db.lock().unwrap();
    serde_json::to_vec(&Beacon {
        service: SERVICE.into(),
        name: db.profile.name.clone(),
        avatar: db.profile.avatar.clone(),
        cert: app.identity.cert.clone(),
        port: app.port,
        ask,
    })
    .unwrap()
}
pub(crate) fn register(app: &App, ip: Ipv4Addr, data: &[u8]) -> bool {
    let Ok(b) = serde_json::from_slice::<Beacon>(data) else {
        return false;
    };
    if b.service != SERVICE
        || b.cert == app.identity.cert
        || b.cert.len() > 1500
        || b.cert.len() < 128
        || b.port == 0
        || clean_name(&b.name).is_empty()
        || b.avatar.len() > 12000
    {
        return false;
    }
    let key = hash(b.cert.as_bytes());
    let mut peers = app.peers.lock().unwrap();
    if peers.len() >= 100 && !peers.contains_key(&key) {
        return false;
    }
    let avatar = if b.avatar.is_empty() {
        peers
            .get(&key)
            .map(|p| p.avatar.clone())
            .unwrap_or_default()
    } else {
        b.avatar
    };
    peers.insert(
        key,
        Peer {
            name: clean_name(&b.name),
            avatar,
            cert: b.cert,
            addr: SocketAddrV4::new(ip, b.port),
            seen: Instant::now(),
        },
    );
    b.ask
}

pub fn discover(app: Arc<App>, socket: UdpSocket) -> io::Result<()> {
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(Duration::from_millis(400)))?;
    socket.set_multicast_ttl_v4(1)?;
    let loopback = socket.local_addr()?.ip().is_loopback();
    let group = socket2::SockRef::from(&socket);
    group.set_multicast_loop_v4(true)?;
    thread::spawn(move || {
        let mut last = None::<Instant>;
        let mut adapters = vec![];
        let mut buf = [0u8; 16384];
        let mut manual = None::<(Ipv4Addr, Instant)>;
        while !app.stop.load(Ordering::Relaxed) {
            if !app.online.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(400));
                continue;
            }
            let update = app.refresh.swap(false, Ordering::Relaxed);
            if update || last.is_none_or(|t| t.elapsed().as_secs() >= 3) {
                let current = if loopback { vec![] } else { interfaces() };
                *app.ips.lock().unwrap() = current.iter().map(|a| a.ip.to_string()).collect();
                let data = beacon(&app, update);
                // Offer a compact fallback on Wi-Fi networks that drop fragmented UDP.
                let compact = if data.len() > 1300 {
                    let mut b = serde_json::from_slice::<Beacon>(&data).unwrap();
                    b.avatar.clear();
                    Some(serde_json::to_vec(&b).unwrap())
                } else {
                    None
                };
                if let Some((ip, started)) = manual
                    && started.elapsed().as_secs() < 120
                    && on_net(ip, &current)
                {
                    let _ = socket.send_to(&beacon(&app, true), (ip, PORT));
                }
                for a in &current {
                    if !adapters.contains(a) {
                        let _ = socket.join_multicast_v4(&GROUP, &a.ip);
                    }
                    if let Some(b) = a.broadcast
                        && u32::from(a.netmask).count_ones() < 31
                    {
                        let _ = socket.send_to(&data, (b, PORT));
                    }
                    let s = socket2::SockRef::from(&socket);
                    if s.set_multicast_if_v4(&a.ip).is_ok() {
                        let _ = socket.send_to(&data, (GROUP, PORT));
                    }
                    if let Some(bytes) = &compact {
                        if let Some(b) = a.broadcast
                            && u32::from(a.netmask).count_ones() < 31
                        {
                            let _ = socket.send_to(bytes, (b, PORT));
                        }
                        let _ = socket.send_to(bytes, (GROUP, PORT));
                    }
                }
                adapters = current;
                last = Some(Instant::now());
                app.peers
                    .lock()
                    .unwrap()
                    .retain(|_, p| p.seen.elapsed().as_secs() < 30);
            }
            if let Some(ip) = app.probe.lock().unwrap().take()
                && on_net(ip, &adapters)
            {
                manual = Some((ip, Instant::now()));
                let _ = socket.send_to(&beacon(&app, true), (ip, PORT));
            }
            if let Ok((n, SocketAddr::V4(addr))) = socket.recv_from(&mut buf)
                && on_net(*addr.ip(), &adapters)
                && register(&app, *addr.ip(), &buf[..n])
            {
                let _ = socket.send_to(&beacon(&app, false), addr);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
pub fn register_loopback(target: &App, other: &App) -> String {
    register(target, Ipv4Addr::LOCALHOST, &beacon(other, false));
    hash(other.identity.cert.as_bytes())
}

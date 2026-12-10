//! Discovery and transport for `meshlink/1`.
//!
//! M0 provides Bonjour discovery plus a WebSocket echo server and client.
//! The real session layer (pairing, leases, UDP input) lands in M1 and M2,
//! but it will slot into the same `Peer` and listener types.

pub mod input;
pub mod media;
pub mod session;

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use meshlink_proto::{ServiceTxt, CONTROL_PORT, SERVICE_TYPE};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

/// A discovered peer.
#[derive(Debug, Clone)]
pub struct Peer {
    pub fullname: String,
    pub instance: String,
    pub host: String,
    pub addresses: Vec<IpAddr>,
    pub port: u16,
    pub txt: Option<ServiceTxt>,
}

impl Peer {
    /// Best address to dial. IPv4 first, loopback last.
    #[must_use]
    pub fn dial_address(&self) -> Option<IpAddr> {
        let mut sorted = self.addresses.clone();
        sorted.sort_by_key(|addr| address_score(*addr));
        sorted.first().copied()
    }

    /// WebSocket URL for this peer.
    #[must_use]
    pub fn control_url(&self) -> Option<String> {
        let addr = self.dial_address()?;
        let host = match addr {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        };
        Some(format!("ws://{host}:{}", self.port))
    }
}

/// Keeps an mDNS advertisement alive for as long as it is held.
pub struct Advertisement {
    daemon: mdns_sd::ServiceDaemon,
    pub fullname: String,
}

impl Drop for Advertisement {
    fn drop(&mut self) {
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}

/// Advertise this process as a meshlink target.
pub fn advertise(name: &str, port: u16, capabilities: u32) -> Result<Advertisement> {
    let daemon = mdns_sd::ServiceDaemon::new().context("start mdns daemon")?;
    let device_id = device_id();
    let host = format!("meshlink-{}.local.", &device_id[..8.min(device_id.len())]);
    let props = meshlink_proto::ServiceTxt {
        version: meshlink_proto::PROTOCOL_VERSION,
        device_id: device_id.clone(),
        name: name.to_owned(),
        capabilities,
    }
    .pairs()
    .into_iter()
    .collect::<HashMap<_, _>>();

    let info = mdns_sd::ServiceInfo::new(SERVICE_TYPE, name, &host, (), port, Some(props))
        .context("build service info")?
        .enable_addr_auto();
    let fullname = info.get_fullname().to_owned();
    daemon.register(info).context("register service")?;

    Ok(Advertisement { daemon, fullname })
}

/// Browse for peers until the timeout expires.
pub fn browse(timeout: Duration) -> Result<Vec<Peer>> {
    let daemon = mdns_sd::ServiceDaemon::new().context("start mdns daemon")?;
    let receiver = daemon.browse(SERVICE_TYPE).context("browse service")?;
    let deadline = Instant::now() + timeout;
    let mut peers: BTreeMap<String, Peer> = BTreeMap::new();

    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        match receiver.recv_timeout(deadline - now) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                let txt = ServiceTxt::from_pairs(
                    info.get_properties()
                        .iter()
                        .map(|prop| (prop.key(), prop.val_str())),
                );
                let peer = Peer {
                    fullname: info.get_fullname().to_owned(),
                    instance: info
                        .get_fullname()
                        .split('.')
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                    host: info.get_hostname().to_owned(),
                    addresses: info.get_addresses().iter().copied().collect(),
                    port: info.get_port(),
                    txt,
                };
                peers.insert(peer.fullname.clone(), peer);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }

    let _ = daemon.shutdown();
    Ok(peers.into_values().collect())
}

/// Run a WebSocket echo server. Used by the M0 probe.
pub async fn run_echo_server(port: u16) -> Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", port))
        .await
        .with_context(|| format!("bind tcp {port}"))?;
    run_echo_server_on(listener).await
}

/// Run the echo server on an already bound listener.
pub async fn run_echo_server_on(listener: TcpListener) -> Result<()> {
    let port = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
    tracing::info!(port, "echo server listening");
    loop {
        let (stream, addr) = listener.accept().await.context("accept")?;
        tokio::spawn(async move {
            if let Err(error) = echo_connection(stream).await {
                tracing::warn!(%addr, %error, "connection ended");
            }
        });
    }
}

async fn echo_connection(stream: tokio::net::TcpStream) -> Result<()> {
    let ws = tokio_tungstenite::accept_async(stream)
        .await
        .context("websocket handshake")?;
    let (mut sink, mut source) = ws.split();
    while let Some(message) = source.next().await {
        match message.context("read frame")? {
            Message::Text(text) => {
                tracing::debug!(len = text.len(), "echo text");
                sink.send(Message::Text(text)).await.context("send text")?;
            }
            Message::Binary(bytes) => {
                sink.send(Message::Binary(bytes))
                    .await
                    .context("send binary")?;
            }
            Message::Ping(payload) => {
                sink.send(Message::Pong(payload))
                    .await
                    .context("send pong")?;
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    Ok(())
}

/// Connect to a peer and echo one text frame.
pub async fn echo_once(url: &str, text: &str) -> Result<String> {
    let (mut ws, _response) = tokio_tungstenite::connect_async(url)
        .await
        .with_context(|| format!("connect {url}"))?;
    ws.send(Message::Text(text.to_owned().into()))
        .await
        .context("send")?;
    while let Some(message) = ws.next().await {
        match message.context("read")? {
            Message::Text(value) => return Ok(value.to_string()),
            Message::Binary(value) => return Ok(String::from_utf8_lossy(&value).into_owned()),
            Message::Close(_) => anyhow::bail!("peer closed before echo"),
            _ => {}
        }
    }
    anyhow::bail!("stream ended before echo")
}

/// Open a listener on the control port and return its local address.
pub async fn bind_control(port: u16) -> Result<TcpListener> {
    TcpListener::bind(("0.0.0.0", port))
        .await
        .with_context(|| format!("bind control port {port}"))
}

/// Default control port.
#[must_use]
pub const fn default_control_port() -> u16 {
    CONTROL_PORT
}

/// A short, stable-per-process device id. M1 replaces this with a persisted UUID.
#[must_use]
pub fn device_id() -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::process::id().hash(&mut hasher);
    Instant::now().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Rank addresses for dialing. LAN addresses win, VPN and loopback lose.
fn address_score(addr: IpAddr) -> u8 {
    match addr {
        IpAddr::V4(v4) => {
            if v4.is_loopback() {
                9
            } else if v4.is_private() {
                0
            } else if v4.is_link_local() {
                6
            } else if is_cgnat(v4) {
                8
            } else {
                2
            }
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() {
                9
            } else if v6.is_unicast_link_local() {
                7
            } else {
                3
            }
        }
    }
}

fn is_cgnat(addr: std::net::Ipv4Addr) -> bool {
    let octets = addr.octets();
    octets[0] == 100 && (octets[1] & 0xC0) == 64
}

/// Convenience for tests and probes.
#[must_use]
pub fn socket_addr(addr: IpAddr, port: u16) -> SocketAddr {
    SocketAddr::new(addr, port)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn peer(addresses: &[&str]) -> Peer {
        Peer {
            fullname: "test._meshlink._tcp.local.".into(),
            instance: "test".into(),
            host: "test.local.".into(),
            addresses: addresses.iter().map(|a| a.parse().expect("ip")).collect(),
            port: 47800,
            txt: None,
        }
    }

    #[test]
    fn prefers_lan_over_vpn_and_loopback() {
        let peer = peer(&["100.105.192.59", "127.0.0.1", "192.168.1.20", "fe80::1"]);
        assert_eq!(
            peer.dial_address(),
            Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)))
        );
        assert_eq!(
            peer.control_url().as_deref(),
            Some("ws://192.168.1.20:47800")
        );
    }

    #[test]
    fn falls_back_to_public_address() {
        let peer = peer(&["100.105.192.59", "8.8.4.4"]);
        assert_eq!(
            peer.dial_address(),
            Some(IpAddr::V4(Ipv4Addr::new(8, 8, 4, 4)))
        );
    }

    #[test]
    fn brackets_ipv6() {
        let peer = peer(&["2001:db8::1"]);
        assert_eq!(
            peer.control_url().as_deref(),
            Some("ws://[2001:db8::1]:47800")
        );
    }

    #[test]
    fn no_addresses_means_no_url() {
        assert!(peer(&[]).control_url().is_none());
    }

    #[tokio::test]
    async fn echo_server_roundtrip() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(async move {
            let _ = run_echo_server_on(listener).await;
        });
        let reply = echo_once(&format!("ws://127.0.0.1:{port}"), "integration")
            .await
            .expect("echo");
        assert_eq!(reply, "integration");
    }
}

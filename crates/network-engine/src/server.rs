use crate::discovery::{run_udp_discovery_responder, MdnsAdvertiser};
use crate::interfaces::{list_ipv4_interfaces, resolve_bind_plan};
use crate::tls::{load_or_create_node_tls, NodeTlsIdentity};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;
use vericode_core::{
    LanEnvelope, LanErrorPayload, LanMessageType, LanServerStatus, NetworkBindMode,
    UdpDiscoveryBeacon, VericodeError, VericodeResult, MAX_LAN_MESSAGE_BYTES,
};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Callback contract invoked for every parsed WebSocket envelope on the LAN server.
pub trait LanMessageHandler: Send + Sync + 'static {
    fn handle_message(&self, peer_ip: String, envelope: LanEnvelope) -> BoxFuture<'_, LanEnvelope>;
}

/// Configuration for starting the local LAN TLS + WebSocket server.
#[derive(Debug, Clone)]
pub struct LanServerConfig {
    pub data_dir: PathBuf,
    pub node_name: String,
    pub port: u16,
    pub bind_mode: NetworkBindMode,
    pub bind_value: Option<String>,
    pub enable_discovery: bool,
}

/// Running LAN server handle supporting live status queries and graceful stop/rebind.
pub struct LanServerHandle {
    stop_tx: watch::Sender<bool>,
    status: Arc<RwLock<LanServerStatus>>,
    bound_addr: SocketAddr,
    cert_fingerprint: String,
}

impl std::fmt::Debug for LanServerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanServerHandle")
            .field("bound_addr", &self.bound_addr)
            .field("cert_fingerprint", &self.cert_fingerprint)
            .finish()
    }
}

impl LanServerHandle {
    pub fn bound_addr(&self) -> SocketAddr {
        self.bound_addr
    }

    pub fn cert_fingerprint(&self) -> &str {
        &self.cert_fingerprint
    }

    pub fn status(&self) -> LanServerStatus {
        self.status
            .read()
            .map(|g| g.clone())
            .unwrap_or(LanServerStatus {
                running: false,
                bind_address: String::new(),
                port: 0,
                advertised_ips: Vec::new(),
                mdns_active: false,
                udp_discovery_active: false,
                cert_fingerprint: self.cert_fingerprint.clone(),
                last_error: Some("Status lock unavailable".to_string()),
            })
    }

    pub fn shutdown(&self) {
        let _ = self.stop_tx.send(true);
        if let Ok(mut guard) = self.status.write() {
            guard.running = false;
            guard.mdns_active = false;
            guard.udp_discovery_active = false;
        }
    }
}

/// Starts the LAN TCP + TLS + WebSocket server plus optional mDNS and UDP discovery beacons.
pub async fn start_lan_server<H: LanMessageHandler>(
    config: LanServerConfig,
    handler: Arc<H>,
) -> VericodeResult<LanServerHandle> {
    let interfaces = list_ipv4_interfaces();
    let plan = resolve_bind_plan(config.bind_mode, config.bind_value.as_deref(), &interfaces)?;

    let identity: NodeTlsIdentity =
        load_or_create_node_tls(&config.data_dir, &config.node_name, &plan.advertised_ips)?;

    let bind_addr = SocketAddr::new(plan.bind_ip.into(), config.port);
    let listener = TcpListener::bind(bind_addr).await.map_err(|err| {
        VericodeError::Network(format!("Failed to bind LAN server on {bind_addr}: {err}"))
    })?;
    let bound_addr = listener.local_addr().map_err(|err| {
        VericodeError::Network(format!("Failed to query bound LAN socket address: {err}"))
    })?;

    let (stop_tx, stop_rx) = watch::channel(false);

    let initial_status = LanServerStatus {
        running: true,
        bind_address: bound_addr.ip().to_string(),
        port: bound_addr.port(),
        advertised_ips: plan.advertised_ips.clone(),
        mdns_active: false,
        udp_discovery_active: false,
        cert_fingerprint: identity.cert_fingerprint.clone(),
        last_error: None,
    };
    let status = Arc::new(RwLock::new(initial_status));

    // Start TCP + TLS + WebSocket accept loop.
    let accept_stop = stop_rx.clone();
    let acceptor = identity.acceptor.clone();
    tokio::spawn(async move {
        run_accept_loop(listener, acceptor, handler, accept_stop).await;
    });

    if config.enable_discovery {
        let primary_ip = plan
            .advertised_ips
            .first()
            .cloned()
            .unwrap_or_else(|| "127.0.0.1".to_string());

        let beacon = Arc::new(RwLock::new(UdpDiscoveryBeacon {
            service: "vericode".to_string(),
            version: vericode_core::PROTOCOL_VERSION,
            node_name: config.node_name.clone(),
            ip: primary_ip,
            port: bound_addr.port(),
            cert_fingerprint: identity.cert_fingerprint.clone(),
        }));

        // Start mDNS registration and IP change watcher.
        let mdns_stop = stop_rx.clone();
        let mdns_status = status.clone();
        let mdns_beacon = beacon.clone();
        let mdns_node = config.node_name.clone();
        let mdns_fp = identity.cert_fingerprint.clone();
        let mdns_mode = config.bind_mode;
        let mdns_bind_val = config.bind_value.clone();
        let mdns_port = bound_addr.port();
        let mut current_ips = plan.advertised_ips.clone();

        tokio::spawn(async move {
            let mut advertiser = match MdnsAdvertiser::register(
                &mdns_node,
                mdns_port,
                &current_ips,
                &mdns_fp,
            ) {
                Ok(adv) => {
                    if let Ok(mut s) = mdns_status.write() {
                        s.mdns_active = true;
                    }
                    Some(adv)
                }
                Err(err) => {
                    tracing::warn!(error = %err, "mDNS registration unavailable; UDP fallback remains active");
                    None
                }
            };

            let mut stop_watch = mdns_stop;
            let mut interval = tokio::time::interval(Duration::from_secs(15));
            loop {
                tokio::select! {
                    changed = stop_watch.changed() => {
                        if changed.is_err() || *stop_watch.borrow() {
                            break;
                        }
                    }
                    _ = interval.tick() => {
                        let latest_ifaces = list_ipv4_interfaces();
                        if let Ok(next_plan) = resolve_bind_plan(mdns_mode, mdns_bind_val.as_deref(), &latest_ifaces) {
                            if next_plan.advertised_ips != current_ips {
                                current_ips = next_plan.advertised_ips.clone();
                                if let Some(prev) = advertiser.take() {
                                    prev.shutdown();
                                }
                                advertiser = MdnsAdvertiser::register(&mdns_node, mdns_port, &current_ips, &mdns_fp).ok();
                                if let Ok(mut s) = mdns_status.write() {
                                    s.advertised_ips = current_ips.clone();
                                    s.mdns_active = advertiser.is_some();
                                }
                                if let Ok(mut b) = mdns_beacon.write() {
                                    if let Some(ip) = current_ips.first() {
                                        b.ip = ip.clone();
                                    }
                                }
                                tracing::info!(ips = ?current_ips, "Detected LAN IPv4 change; refreshed discovery advertisements");
                            }
                        }
                    }
                }
            }

            if let Some(adv) = advertiser {
                adv.shutdown();
            }
        });

        // Start UDP broadcast fallback responder.
        let udp_stop = stop_rx.clone();
        let udp_status = status.clone();
        tokio::spawn(async move {
            if let Ok(mut s) = udp_status.write() {
                s.udp_discovery_active = true;
            }
            if let Err(err) = run_udp_discovery_responder(beacon, udp_stop).await {
                tracing::warn!(error = %err, "UDP discovery responder unavailable");
                if let Ok(mut s) = udp_status.write() {
                    s.udp_discovery_active = false;
                }
            }
        });
    }

    Ok(LanServerHandle {
        stop_tx,
        status,
        bound_addr,
        cert_fingerprint: identity.cert_fingerprint,
    })
}

async fn run_accept_loop<H: LanMessageHandler>(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    handler: Arc<H>,
    mut stop_rx: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            changed = stop_rx.changed() => {
                if changed.is_err() || *stop_rx.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                let Ok((stream, peer_addr)) = accepted else {
                    continue;
                };
                let acceptor = acceptor.clone();
                let handler = handler.clone();
                tokio::spawn(async move {
                    handle_tls_ws_connection(stream, peer_addr, acceptor, handler).await;
                });
            }
        }
    }
}

async fn handle_tls_ws_connection<H: LanMessageHandler>(
    stream: TcpStream,
    peer_addr: SocketAddr,
    acceptor: TlsAcceptor,
    handler: Arc<H>,
) {
    let peer_ip = peer_addr.ip().to_string();
    let tls_stream = match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(stream)).await {
        Ok(Ok(s)) => s,
        Ok(Err(err)) => {
            tracing::debug!(peer_ip = %peer_ip, error = %err, "LAN TLS handshake failed");
            return;
        }
        Err(_) => return,
    };

    let mut ws_cfg = WebSocketConfig::default();
    ws_cfg.max_message_size = Some(MAX_LAN_MESSAGE_BYTES);
    ws_cfg.max_frame_size = Some(MAX_LAN_MESSAGE_BYTES);

    let ws_stream = match tokio_tungstenite::accept_async_with_config(tls_stream, Some(ws_cfg)).await {
        Ok(ws) => ws,
        Err(err) => {
            tracing::debug!(peer_ip = %peer_ip, error = %err, "LAN WebSocket upgrade failed");
            return;
        }
    };

    let (mut write, mut read) = ws_stream.split();

    while let Some(next_msg) = read.next().await {
        let msg = match next_msg {
            Ok(m) => m,
            Err(_) => break,
        };

        match msg {
            Message::Text(text) => {
                if text.len() > MAX_LAN_MESSAGE_BYTES {
                    let err_env = LanEnvelope::response(
                        "oversized".to_string(),
                        LanMessageType::Error,
                        json!(LanErrorPayload {
                            code: "PAYLOAD_TOO_LARGE".to_string(),
                            message: "Message exceeds 16 KiB size limit".to_string(),
                        }),
                    );
                    if let Ok(serialized) = serde_json::to_string(&err_env) {
                        let _ = write.send(Message::Text(serialized.into())).await;
                    }
                    break;
                }

                let response = match serde_json::from_str::<LanEnvelope>(&text) {
                    Ok(env) => handler.handle_message(peer_ip.clone(), env).await,
                    Err(_) => LanEnvelope::response(
                        "malformed".to_string(),
                        LanMessageType::Error,
                        json!(LanErrorPayload {
                            code: "INVALID_JSON".to_string(),
                            message: "Malformed LAN envelope JSON".to_string(),
                        }),
                    ),
                };

                if let Ok(serialized) = serde_json::to_string(&response) {
                    if write.send(Message::Text(serialized.into())).await.is_err() {
                        break;
                    }
                }
            }
            Message::Ping(data) => {
                if write.send(Message::Pong(data)).await.is_err() {
                    break;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
}

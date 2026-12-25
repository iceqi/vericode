use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use tokio::net::UdpSocket;
use tokio::sync::watch;
use vericode_core::{
    UdpDiscoveryBeacon, VericodeError, VericodeResult, MDNS_SERVICE_TYPE, PROTOCOL_VERSION,
    UDP_DISCOVERY_PORT,
};

pub const UDP_PROBE_PAYLOAD: &str = "VERICODE_DISCOVER_V1";

/// Manages `_vericode._tcp.local.` mDNS registration for LAN discovery.
pub struct MdnsAdvertiser {
    daemon: ServiceDaemon,
    fullname: Option<String>,
}

impl MdnsAdvertiser {
    pub fn register(
        node_name: &str,
        port: u16,
        advertised_ips: &[String],
        cert_fingerprint: &str,
    ) -> VericodeResult<Self> {
        let daemon = ServiceDaemon::new()
            .map_err(|err| VericodeError::Network(format!("Failed to start mDNS daemon: {err}")))?;

        let safe_host = sanitize_mdns_label(node_name);
        let host_fqdn = format!("{safe_host}.local.");
        let ip_list = advertised_ips.join(",");

        let mut props = HashMap::new();
        props.insert("v".to_string(), PROTOCOL_VERSION.to_string());
        props.insert("node".to_string(), node_name.to_string());
        props.insert("fp".to_string(), cert_fingerprint.to_string());

        let service_info = ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            &safe_host,
            &host_fqdn,
            ip_list.as_str(),
            port,
            Some(props),
        )
        .map_err(|err| VericodeError::Network(format!("Failed to build mDNS service info: {err}")))?;

        let fullname = service_info.get_fullname().to_string();
        daemon
            .register(service_info)
            .map_err(|err| VericodeError::Network(format!("Failed to register mDNS service: {err}")))?;

        Ok(Self {
            daemon,
            fullname: Some(fullname),
        })
    }

    pub fn shutdown(mut self) {
        if let Some(name) = self.fullname.take() {
            let _ = self.daemon.unregister(&name);
        }
        let _ = self.daemon.shutdown();
    }
}

fn sanitize_mdns_label(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if ch == ' ' || ch == '_' {
            out.push('-');
        }
        if out.len() >= 32 {
            break;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "vericode-node".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Runs the fallback UDP broadcast discovery responder on `UDP_DISCOVERY_PORT`.
/// Replies only to valid `VERICODE_DISCOVER_V1` probes with the current node beacon.
pub async fn run_udp_discovery_responder(
    beacon_state: Arc<RwLock<UdpDiscoveryBeacon>>,
    mut stop_rx: watch::Receiver<bool>,
) -> VericodeResult<()> {
    let bind_addr: SocketAddr = format!("0.0.0.0:{UDP_DISCOVERY_PORT}")
        .parse()
        .expect("valid udp bind addr");

    let socket = UdpSocket::bind(bind_addr).await.map_err(|err| {
        VericodeError::Network(format!(
            "Failed to bind UDP discovery responder on port {UDP_DISCOVERY_PORT}: {err}"
        ))
    })?;
    let _ = socket.set_broadcast(true);

    let mut buf = [0u8; 512];
    loop {
        tokio::select! {
            changed = stop_rx.changed() => {
                if changed.is_err() || *stop_rx.borrow() {
                    break;
                }
            }
            recv = socket.recv_from(&mut buf) => {
                let Ok((len, peer)) = recv else {
                    continue;
                };
                let probe = std::str::from_utf8(&buf[..len]).unwrap_or("").trim();
                if probe != UDP_PROBE_PAYLOAD {
                    continue;
                }
                let payload = {
                    let guard = beacon_state.read().ok();
                    guard.and_then(|b| serde_json::to_vec(&*b).ok())
                };
                if let Some(bytes) = payload {
                    let _ = socket.send_to(&bytes, peer).await;
                }
            }
        }
    }

    Ok(())
}

pub mod discovery;
pub mod interfaces;
pub mod server;
pub mod tls;

pub use discovery::{MdnsAdvertiser, UDP_PROBE_PAYLOAD};
pub use interfaces::{list_ipv4_interfaces, resolve_bind_plan, ResolvedBindPlan};
pub use server::{start_lan_server, BoxFuture, LanMessageHandler, LanServerConfig, LanServerHandle};
pub use tls::{load_or_create_node_tls, sha256_hex, NodeTlsIdentity};

use vericode_core::{ModuleHealth, ModuleState, DEFAULT_LAN_PORT};

/// LAN TCP + TLS + WebSocket transport and mDNS / UDP discovery engine.
#[derive(Debug)]
pub struct NetworkEngine {
    port: u16,
    listening: bool,
}

impl Default for NetworkEngine {
    fn default() -> Self {
        Self {
            port: DEFAULT_LAN_PORT,
            listening: false,
        }
    }
}

impl NetworkEngine {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            listening: false,
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn set_listening(&mut self, listening: bool, port: u16) {
        self.listening = listening;
        self.port = port;
    }

    pub fn health(&self) -> ModuleHealth {
        ModuleHealth {
            module: "network-engine".to_string(),
            state: if self.listening {
                ModuleState::Ready
            } else {
                ModuleState::Idle
            },
            detail: Some(format!("port {}", self.port)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use futures_util::{SinkExt, StreamExt};
    use rustls_pki_types::{CertificateDer, ServerName};
    use serde_json::json;
    use std::sync::Arc;
    use tempfile::tempdir;
    use tokio::net::TcpStream;
    use tokio_rustls::rustls::{ClientConfig, RootCertStore};
    use tokio_rustls::TlsConnector;
    use tokio_tungstenite::tungstenite::Message;
    use vericode_core::{LanEnvelope, LanMessageType, NetworkBindMode};

    struct PingHandler;

    impl LanMessageHandler for PingHandler {
        fn handle_message(&self, _peer_ip: String, envelope: LanEnvelope) -> BoxFuture<'_, LanEnvelope> {
            Box::pin(async move {
                match envelope.msg_type {
                    LanMessageType::Ping => LanEnvelope::response(
                        envelope.message_id,
                        LanMessageType::Pong,
                        json!({ "ok": true }),
                    ),
                    _ => LanEnvelope::response(
                        envelope.message_id,
                        LanMessageType::Error,
                        json!({ "code": "UNSUPPORTED", "message": "unsupported" }),
                    ),
                }
            })
        }
    }

    #[test]
    fn default_network_engine_uses_prd_port() {
        let engine = NetworkEngine::default();
        assert_eq!(engine.port(), 18765);
        assert_eq!(engine.health().state, ModuleState::Idle);
    }

    #[tokio::test]
    async fn tls_websocket_server_roundtrips_ping_pong_with_pinned_self_signed_cert() {
        let dir = tempdir().expect("tempdir");
        let handle = start_lan_server(
            LanServerConfig {
                data_dir: dir.path().to_path_buf(),
                node_name: "TestPC".to_string(),
                port: 0,
                bind_mode: NetworkBindMode::ManualIp,
                bind_value: Some("127.0.0.1".to_string()),
                enable_discovery: false,
            },
            Arc::new(PingHandler),
        )
        .await
        .expect("start lan server");

        // Load the server's generated self-signed cert as trusted root (simulating pinned fingerprint).
        let cert_der = std::fs::read(dir.path().join("tls/node.crt.der")).expect("read cert");
        assert_eq!(sha256_hex(&cert_der), handle.cert_fingerprint());

        #[allow(deprecated)]
        let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from(cert_der)).expect("add cert");
        let client_cfg = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = TlsConnector::from(Arc::new(client_cfg));

        let tcp = TcpStream::connect(handle.bound_addr()).await.expect("tcp connect");
        let tls = connector
            .connect(ServerName::try_from("localhost").unwrap(), tcp)
            .await
            .expect("tls connect");

        let url = format!("wss://localhost:{}/", handle.bound_addr().port());
        let (mut ws, _) = tokio_tungstenite::client_async(url, tls)
            .await
            .expect("ws handshake");

        let ping = LanEnvelope {
            version: 1,
            message_id: "ping-test-001".to_string(),
            device_id: None,
            token: None,
            msg_type: LanMessageType::Ping,
            timestamp: Utc::now().timestamp(),
            expires_at: None,
            payload: json!({}),
        };
        ws.send(Message::Text(serde_json::to_string(&ping).unwrap().into()))
            .await
            .expect("send ping");

        let reply_msg = ws.next().await.expect("ws frame").expect("ws ok");
        let Message::Text(reply_text) = reply_msg else {
            panic!("expected text frame");
        };
        let reply: LanEnvelope = serde_json::from_str(&reply_text).expect("parse reply");
        assert_eq!(reply.msg_type, LanMessageType::Pong);
        assert_eq!(reply.message_id, "ping-test-001");

        handle.shutdown();
    }
}

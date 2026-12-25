use rcgen::{CertificateParams, DnType, KeyPair, SanType};
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;
use vericode_core::{VericodeError, VericodeResult};

/// Loaded or freshly generated node TLS identity used for LAN TLS + WebSocket encryption.
#[derive(Clone)]
pub struct NodeTlsIdentity {
    pub acceptor: TlsAcceptor,
    pub cert_fingerprint: String,
    pub cert_der: Vec<u8>,
}

impl std::fmt::Debug for NodeTlsIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeTlsIdentity")
            .field("cert_fingerprint", &self.cert_fingerprint)
            .finish()
    }
}

/// Loads an existing node certificate from `<data_dir>/tls/` or generates a new self-signed ECDSA cert.
pub fn load_or_create_node_tls(
    data_dir: &Path,
    node_name: &str,
    san_ips: &[String],
) -> VericodeResult<NodeTlsIdentity> {
    let tls_dir = data_dir.join("tls");
    std::fs::create_dir_all(&tls_dir).map_err(|err| {
        VericodeError::Network(format!("Failed to prepare TLS certificate directory: {err}"))
    })?;

    let cert_path = tls_dir.join("node.crt.der");
    let key_path = tls_dir.join("node.key.der");

    let (cert_der, key_der) = if cert_path.exists() && key_path.exists() {
        let cert = std::fs::read(&cert_path).map_err(|err| {
            VericodeError::Network(format!("Failed to read node TLS certificate: {err}"))
        })?;
        let key = std::fs::read(&key_path).map_err(|err| {
            VericodeError::Network(format!("Failed to read node TLS private key: {err}"))
        })?;
        (cert, key)
    } else {
        let generated = generate_self_signed_cert(node_name, san_ips)?;
        std::fs::write(&cert_path, &generated.0).map_err(|err| {
            VericodeError::Network(format!("Failed to persist node TLS certificate: {err}"))
        })?;
        std::fs::write(&key_path, &generated.1).map_err(|err| {
            VericodeError::Network(format!("Failed to persist node TLS private key: {err}"))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
        }
        generated
    };

    let cert_fingerprint = sha256_hex(&cert_der);
    let acceptor = build_tls_acceptor(cert_der.clone(), key_der)?;

    Ok(NodeTlsIdentity {
        acceptor,
        cert_fingerprint,
        cert_der,
    })
}

fn generate_self_signed_cert(
    node_name: &str,
    san_ips: &[String],
) -> VericodeResult<(Vec<u8>, Vec<u8>)> {
    let mut params = CertificateParams::new(vec!["localhost".to_string(), "vericode.local".to_string()])
        .map_err(|err| VericodeError::Network(format!("Failed to build cert params: {err}")))?;

    params
        .distinguished_name
        .push(DnType::CommonName, format!("Vericode {node_name}"));

    if let Ok(loopback) = "127.0.0.1".parse::<IpAddr>() {
        params.subject_alt_names.push(SanType::IpAddress(loopback));
    }
    for ip_str in san_ips {
        if let Ok(ip) = ip_str.parse::<IpAddr>() {
            params.subject_alt_names.push(SanType::IpAddress(ip));
        }
    }

    let key_pair = KeyPair::generate()
        .map_err(|err| VericodeError::Network(format!("Failed to generate TLS keypair: {err}")))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|err| VericodeError::Network(format!("Failed to sign TLS certificate: {err}")))?;

    Ok((cert.der().to_vec(), key_pair.serialize_der()))
}

fn build_tls_acceptor(cert_der: Vec<u8>, key_der: Vec<u8>) -> VericodeResult<TlsAcceptor> {
    #[allow(deprecated)]
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let cert_chain = vec![CertificateDer::from(cert_der)];
    let private_key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der));

    let server_config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| VericodeError::Network(format!("TLS protocol config error: {err}")))?
        .with_no_client_auth()
        .with_single_cert(cert_chain, private_key)
        .map_err(|err| VericodeError::Network(format!("TLS certificate config error: {err}")))?;

    Ok(TlsAcceptor::from(Arc::new(server_config)))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

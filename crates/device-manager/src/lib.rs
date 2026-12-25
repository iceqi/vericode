use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use vericode_core::{
    LanEnvelope, ModuleHealth, ModuleState, PairingSessionInfo, Redacted, VericodeError,
    VericodeResult, MAX_CLOCK_DRIFT_SECS, PROTOCOL_VERSION,
};

pub const PAIRING_TTL_SECONDS: i64 = 180;
const RATE_LIMIT_WINDOW_SECS: i64 = 60;
const RATE_LIMIT_MAX_REQUESTS: usize = 30;
const PAIR_RATE_LIMIT_MAX_ATTEMPTS: usize = 8;

#[derive(Debug, Clone)]
struct ActivePairing {
    code: String,
    expires_at: DateTime<Utc>,
    info: PairingSessionInfo,
}

/// Manages one-time pairing sessions, device tokens, replay validation, and per-IP rate limiting.
#[derive(Debug, Clone)]
pub struct DeviceManager {
    active_pairing: Arc<Mutex<Option<ActivePairing>>>,
    general_limiter: Arc<Mutex<HashMap<String, VecDeque<i64>>>>,
    pair_limiter: Arc<Mutex<HashMap<String, VecDeque<i64>>>>,
    paired_count: Arc<Mutex<usize>>,
}

impl Default for DeviceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceManager {
    pub fn new() -> Self {
        Self {
            active_pairing: Arc::new(Mutex::new(None)),
            general_limiter: Arc::new(Mutex::new(HashMap::new())),
            pair_limiter: Arc::new(Mutex::new(HashMap::new())),
            paired_count: Arc::new(Mutex::new(0)),
        }
    }

    pub fn set_paired_count(&self, count: usize) {
        if let Ok(mut guard) = self.paired_count.lock() {
            *guard = count;
        }
    }

    pub fn health(&self) -> ModuleHealth {
        let count = self.paired_count.lock().map(|g| *g).unwrap_or(0);
        ModuleHealth {
            module: "device-manager".to_string(),
            state: ModuleState::Ready,
            detail: Some(format!("{count} paired devices")),
        }
    }

    /// Generates a fresh 6-digit one-time pairing session valid for 3 minutes.
    pub fn start_pairing_session(
        &self,
        node_name: String,
        ip_addresses: Vec<String>,
        port: u16,
        cert_fingerprint: String,
    ) -> VericodeResult<PairingSessionInfo> {
        let pairing_code = generate_six_digit_code()?;
        let expires_at = Utc::now() + Duration::seconds(PAIRING_TTL_SECONDS);
        let primary_host = ip_addresses
            .first()
            .cloned()
            .unwrap_or_else(|| "127.0.0.1".to_string());

        let qr_payload = format!(
            "vericode://pair?v={}&code={}&host={}&port={}&fp={}&name={}",
            PROTOCOL_VERSION,
            pairing_code,
            primary_host,
            port,
            cert_fingerprint,
            url_encode_simple(&node_name)
        );

        let info = PairingSessionInfo {
            pairing_code: pairing_code.clone(),
            expires_at,
            node_name,
            ip_addresses,
            port,
            cert_fingerprint,
            qr_payload,
        };

        let mut guard = self
            .active_pairing
            .lock()
            .map_err(|_| VericodeError::Internal("Pairing lock poisoned".to_string()))?;
        *guard = Some(ActivePairing {
            code: pairing_code,
            expires_at,
            info: info.clone(),
        });

        Ok(info)
    }

    /// Returns the currently active pairing session if still valid.
    pub fn current_pairing_session(&self) -> Option<PairingSessionInfo> {
        let mut guard = self.active_pairing.lock().ok()?;
        let active = guard.as_ref()?;
        if active.expires_at <= Utc::now() {
            *guard = None;
            return None;
        }
        Some(active.info.clone())
    }

    /// Cancels any pending pairing code immediately.
    pub fn cancel_pairing_session(&self) {
        if let Ok(mut guard) = self.active_pairing.lock() {
            *guard = None;
        }
    }

    /// Validates and atomically consumes the active one-time pairing code.
    pub fn consume_pairing_code(&self, candidate_code: &str) -> VericodeResult<()> {
        let mut guard = self
            .active_pairing
            .lock()
            .map_err(|_| VericodeError::Internal("Pairing lock poisoned".to_string()))?;

        let Some(active) = guard.as_ref() else {
            return Err(VericodeError::Unauthorized(
                "No active pairing session on this desktop".to_string(),
            ));
        };

        if active.expires_at <= Utc::now() {
            *guard = None;
            return Err(VericodeError::Unauthorized(
                "Pairing code has expired; generate a new code on desktop".to_string(),
            ));
        }

        if !constant_time_eq(active.code.as_bytes(), candidate_code.trim().as_bytes()) {
            return Err(VericodeError::Unauthorized(
                "Invalid pairing code".to_string(),
            ));
        }

        // One-time use: clear immediately after verification succeeds.
        *guard = None;
        Ok(())
    }

    /// Enforces per-peer sliding-window rate limit for LAN requests.
    pub fn check_rate_limit(&self, peer_key: &str, is_pairing: bool) -> VericodeResult<()> {
        let now = Utc::now().timestamp();
        let cutoff = now - RATE_LIMIT_WINDOW_SECS;
        let (mutex, max_allowed) = if is_pairing {
            (&self.pair_limiter, PAIR_RATE_LIMIT_MAX_ATTEMPTS)
        } else {
            (&self.general_limiter, RATE_LIMIT_MAX_REQUESTS)
        };

        let mut guard = mutex
            .lock()
            .map_err(|_| VericodeError::Internal("Rate limiter lock poisoned".to_string()))?;
        let bucket = guard.entry(peer_key.to_string()).or_default();
        while bucket.front().is_some_and(|&ts| ts < cutoff) {
            bucket.pop_front();
        }
        if bucket.len() >= max_allowed {
            return Err(VericodeError::Unauthorized(
                "Rate limit exceeded; please retry shortly".to_string(),
            ));
        }
        bucket.push_back(now);
        Ok(())
    }
}

/// Generates a cryptographically secure 6-digit one-time pairing code.
pub fn generate_six_digit_code() -> VericodeResult<String> {
    let mut buf = [0u8; 4];
    getrandom::getrandom(&mut buf)
        .map_err(|err| VericodeError::Internal(format!("OS CSPRNG failure: {err}")))?;
    let num = u32::from_be_bytes(buf) % 1_000_000;
    Ok(format!("{num:06}"))
}

/// Generates a 256-bit cryptographically secure device token (raw value is redacted in logs).
pub fn generate_device_token() -> VericodeResult<Redacted<String>> {
    let mut buf = [0u8; 32];
    getrandom::getrandom(&mut buf)
        .map_err(|err| VericodeError::Internal(format!("OS CSPRNG failure: {err}")))?;
    Ok(Redacted::new(hex::encode(buf)))
}

/// Computes the SHA-256 hex digest stored in SQLite `device_tokens.token_hash`.
pub fn hash_device_token(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    hex::encode(hasher.finalize())
}

/// Validates protocol version, non-empty message_id, clock drift, and expiration.
pub fn validate_envelope_freshness(envelope: &LanEnvelope, now_unix: i64) -> VericodeResult<()> {
    if envelope.version != PROTOCOL_VERSION {
        return Err(VericodeError::InvalidInput(format!(
            "Unsupported protocol version {}",
            envelope.version
        )));
    }
    let msg_id = envelope.message_id.trim();
    if msg_id.len() < 4 || msg_id.len() > 128 {
        return Err(VericodeError::InvalidInput(
            "Invalid message_id length".to_string(),
        ));
    }
    if (now_unix - envelope.timestamp).abs() > MAX_CLOCK_DRIFT_SECS {
        return Err(VericodeError::Unauthorized(
            "Message timestamp outside allowed replay window".to_string(),
        ));
    }
    if let Some(expires_at) = envelope.expires_at {
        if expires_at <= now_unix {
            return Err(VericodeError::InvalidInput(
                "Message has already expired".to_string(),
            ));
        }
    }
    Ok(())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn url_encode_simple(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use vericode_core::LanMessageType;

    #[test]
    fn device_manager_reports_ready() {
        let manager = DeviceManager::new();
        assert_eq!(manager.health().state, ModuleState::Ready);
    }

    #[test]
    fn pairing_code_is_one_time_and_rejects_wrong_code() {
        let manager = DeviceManager::new();
        let session = manager
            .start_pairing_session(
                "Office-Mac".to_string(),
                vec!["192.168.1.50".to_string()],
                18765,
                "aabbcc".to_string(),
            )
            .expect("start pairing");

        assert_eq!(session.pairing_code.len(), 6);
        assert!(session.qr_payload.starts_with("vericode://pair?"));

        assert!(manager.consume_pairing_code("000000").is_err() || session.pairing_code == "000000");
        manager
            .consume_pairing_code(&session.pairing_code)
            .expect("first consume succeeds");
        assert!(manager.consume_pairing_code(&session.pairing_code).is_err());
    }

    #[test]
    fn validates_replay_window_and_rate_limits() {
        let now = Utc::now().timestamp();
        let stale = LanEnvelope {
            version: 1,
            message_id: "msg-1234".to_string(),
            device_id: Some("dev-1".to_string()),
            token: None,
            msg_type: LanMessageType::OtpReceived,
            timestamp: now - 600,
            expires_at: None,
            payload: json!({}),
        };
        assert!(validate_envelope_freshness(&stale, now).is_err());

        let manager = DeviceManager::new();
        for _ in 0..PAIR_RATE_LIMIT_MAX_ATTEMPTS {
            assert!(manager.check_rate_limit("192.168.1.99", true).is_ok());
        }
        assert!(manager.check_rate_limit("192.168.1.99", true).is_err());
    }

    #[test]
    fn device_token_hashes_deterministically_and_redacts_in_debug() {
        let token = generate_device_token().expect("token");
        assert_eq!(token.expose().len(), 64);
        assert_eq!(format!("{token:?}"), "[REDACTED]");
        let h1 = hash_device_token(token.expose());
        let h2 = hash_device_token(token.expose());
        assert_eq!(h1, h2);
        assert_ne!(h1, *token.expose());
    }
}

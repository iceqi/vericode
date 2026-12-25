use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_LAN_MESSAGE_BYTES: usize = 16 * 1024;
pub const MAX_CLOCK_DRIFT_SECS: i64 = 300;
pub const MDNS_SERVICE_TYPE: &str = "_vericode._tcp.local.";
pub const UDP_DISCOVERY_PORT: u16 = 18766;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanMessageType {
    #[serde(rename = "pair.request")]
    PairRequest,
    #[serde(rename = "pair.response")]
    PairResponse,
    #[serde(rename = "otp.received")]
    OtpReceived,
    #[serde(rename = "ack")]
    Ack,
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "ping")]
    Ping,
    #[serde(rename = "pong")]
    Pong,
}

/// Versioned LAN WebSocket message envelope shared between desktop (Rust) and Android (Kotlin).
#[derive(Clone, Serialize, Deserialize)]
pub struct LanEnvelope {
    pub version: u8,
    pub message_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(rename = "type")]
    pub msg_type: LanMessageType,
    pub timestamp: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub payload: Value,
}

impl fmt::Debug for LanEnvelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LanEnvelope")
            .field("version", &self.version)
            .field("message_id", &self.message_id)
            .field("device_id", &self.device_id)
            .field("token", &self.token.as_ref().map(|_| "[REDACTED]"))
            .field("msg_type", &self.msg_type)
            .field("timestamp", &self.timestamp)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl LanEnvelope {
    pub fn response(
        message_id: String,
        msg_type: LanMessageType,
        payload: Value,
    ) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            message_id,
            device_id: None,
            token: None,
            msg_type,
            timestamp: Utc::now().timestamp(),
            expires_at: None,
            payload,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairRequestPayload {
    pub pairing_code: String,
    pub device_name: String,
    #[serde(default = "default_android_platform")]
    pub platform: String,
}

fn default_android_platform() -> String {
    "android".to_string()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PairResponsePayload {
    pub accepted: bool,
    pub device_id: String,
    pub device_token: String,
    pub node_name: String,
    pub cert_fingerprint: String,
}

impl fmt::Debug for PairResponsePayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairResponsePayload")
            .field("accepted", &self.accepted)
            .field("device_id", &self.device_id)
            .field("device_token", &"[REDACTED]")
            .field("node_name", &self.node_name)
            .field("cert_fingerprint", &self.cert_fingerprint)
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct OtpReceivedPayload {
    /// Optional pre-extracted code (backward compatibility).
    /// Standard Android v1 clients forward full `sms_body` and let the desktop extract the OTP.
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default = "default_sms_source")]
    pub source: String,
    pub sender: String,
    #[serde(default)]
    pub source_name: Option<String>,
    /// Full SMS text forwarded over encrypted LAN TLS/WebSocket for desktop-side extraction.
    #[serde(default)]
    pub sms_body: Option<String>,
    #[serde(default)]
    pub expires_minutes: Option<u32>,
}

fn default_sms_source() -> String {
    "sms".to_string()
}

impl fmt::Debug for OtpReceivedPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OtpReceivedPayload")
            .field("code", &self.code.as_ref().map(|_| "[REDACTED]"))
            .field("source", &self.source)
            .field("sender", &self.sender)
            .field("source_name", &self.source_name)
            .field("sms_body", &self.sms_body.as_ref().map(|_| "[REDACTED]"))
            .field("expires_minutes", &self.expires_minutes)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AckPayload {
    pub message_id: String,
    pub deduplicated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanErrorPayload {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UdpDiscoveryBeacon {
    pub service: String,
    pub version: u8,
    pub node_name: String,
    pub ip: String,
    pub port: u16,
    pub cert_fingerprint: String,
}

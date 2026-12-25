use crate::ai::AiRuntime;
use crate::device::DeviceRuntime;
use crate::notification::NotificationRuntime;
use crate::rules::RuleRuntime;
use chrono::{Duration, Utc};
use serde_json::json;
use std::sync::{Arc, Mutex};
use vericode_core::{
    CreateOtpRecordInput, LanEnvelope, LanErrorPayload, LanMessageType, LanServerStatus,
    ModuleHealth, ModuleState, NetworkInterfaceInfo, NormalizedEmail, OtpReceivedPayload,
    OtpSourceType, PairRequestPayload, PairResponsePayload, VericodeResult, DEFAULT_LAN_PORT,
};
use vericode_device_manager::{
    generate_device_token, hash_device_token, validate_envelope_freshness, DeviceManager,
};
use vericode_network_engine::{
    list_ipv4_interfaces, start_lan_server, BoxFuture, LanMessageHandler, LanServerConfig,
    LanServerHandle,
};
use vericode_storage::StorageService;

const MAX_SMS_BODY_CHARS: usize = 2048;

/// Handles authenticated and pairing LAN WebSocket envelopes for this desktop node.
struct DesktopLanHandler {
    storage: StorageService,
    device_manager: DeviceManager,
    rules: RuleRuntime,
    ai: AiRuntime,
    notification: NotificationRuntime,
    node_name: String,
    cert_fingerprint: String,
}

impl LanMessageHandler for DesktopLanHandler {
    fn handle_message(&self, peer_ip: String, envelope: LanEnvelope) -> BoxFuture<'_, LanEnvelope> {
        Box::pin(async move { self.process_message(&peer_ip, envelope).await })
    }
}

impl DesktopLanHandler {
    async fn process_message(&self, peer_ip: &str, envelope: LanEnvelope) -> LanEnvelope {
        let msg_id = envelope.message_id.clone();
        let is_pair = envelope.msg_type == LanMessageType::PairRequest;

        if let Err(err) = self.device_manager.check_rate_limit(peer_ip, is_pair) {
            return error_envelope(msg_id, "RATE_LIMITED", err.to_string());
        }

        if let Err(err) = validate_envelope_freshness(&envelope, Utc::now().timestamp()) {
            return error_envelope(msg_id, err.code(), err.to_string());
        }

        match envelope.msg_type {
            LanMessageType::Ping => LanEnvelope::response(
                msg_id,
                LanMessageType::Pong,
                json!({
                    "node_name": self.node_name,
                    "cert_fingerprint": self.cert_fingerprint,
                }),
            ),
            LanMessageType::PairRequest => self.handle_pair_request(peer_ip, msg_id, envelope).await,
            LanMessageType::OtpReceived => self.handle_otp_received(peer_ip, msg_id, envelope).await,
            _ => error_envelope(
                msg_id,
                "UNSUPPORTED_TYPE",
                "Unsupported LAN message type".to_string(),
            ),
        }
    }

    async fn handle_pair_request(
        &self,
        peer_ip: &str,
        msg_id: String,
        envelope: LanEnvelope,
    ) -> LanEnvelope {
        let req: PairRequestPayload = match serde_json::from_value(envelope.payload) {
            Ok(p) => p,
            Err(_) => {
                return error_envelope(
                    msg_id,
                    "INVALID_PAYLOAD",
                    "Invalid pair.request payload".to_string(),
                )
            }
        };

        if let Err(err) = self.device_manager.consume_pairing_code(&req.pairing_code) {
            return error_envelope(msg_id, "UNAUTHORIZED", err.to_string());
        }

        let raw_token = match generate_device_token() {
            Ok(t) => t,
            Err(err) => return error_envelope(msg_id, err.code(), err.to_string()),
        };
        let token_hash = hash_device_token(raw_token.expose());

        let device = match self
            .storage
            .create_paired_device(&req.device_name, &req.platform, Some(peer_ip), &token_hash)
            .await
        {
            Ok(d) => d,
            Err(err) => return error_envelope(msg_id, err.code(), err.to_string()),
        };

        if let Ok(list) = self.storage.list_devices().await {
            self.device_manager.set_paired_count(list.len());
        }
        self.notification.emit_otp_updated();

        tracing::info!(device_id = %device.id, peer_ip = %peer_ip, "Paired new LAN device");

        LanEnvelope::response(
            msg_id,
            LanMessageType::PairResponse,
            json!(PairResponsePayload {
                accepted: true,
                device_id: device.id,
                device_token: raw_token.expose().clone(),
                node_name: self.node_name.clone(),
                cert_fingerprint: self.cert_fingerprint.clone(),
            }),
        )
    }

    async fn handle_otp_received(
        &self,
        peer_ip: &str,
        msg_id: String,
        envelope: LanEnvelope,
    ) -> LanEnvelope {
        let Some(device_id) = envelope.device_id.as_deref() else {
            return error_envelope(
                msg_id,
                "UNAUTHORIZED",
                "Missing device_id for authenticated message".to_string(),
            );
        };
        let Some(raw_token) = envelope.token.as_deref() else {
            return error_envelope(
                msg_id,
                "UNAUTHORIZED",
                "Missing device token".to_string(),
            );
        };

        let token_hash = hash_device_token(raw_token);
        let device = match self
            .storage
            .authenticate_device(device_id, &token_hash, Some(peer_ip))
            .await
        {
            Ok(Some(d)) => d,
            Ok(None) => {
                return error_envelope(
                    msg_id,
                    "UNAUTHORIZED",
                    "Device is unpaired or token has been revoked".to_string(),
                )
            }
            Err(err) => return error_envelope(msg_id, err.code(), err.to_string()),
        };

        if !device.allow_receive {
            return error_envelope(
                msg_id,
                "DEVICE_DISABLED",
                "Receiving codes from this device is currently disabled".to_string(),
            );
        }

        let payload: OtpReceivedPayload = match serde_json::from_value(envelope.payload) {
            Ok(p) => p,
            Err(_) => {
                return error_envelope(
                    msg_id,
                    "INVALID_PAYLOAD",
                    "Invalid otp.received payload".to_string(),
                )
            }
        };

        let settings = match self.storage.get_app_settings().await {
            Ok(s) => s,
            Err(err) => return error_envelope(msg_id, err.code(), err.to_string()),
        };

        let sender = payload.sender.trim().to_string();
        let sms_body = payload
            .sms_body
            .as_deref()
            .map(normalize_sms_body)
            .filter(|s| !s.is_empty());

        let direct_code = payload
            .code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if sms_body.is_none() && direct_code.is_none() {
            return error_envelope(
                msg_id,
                "INVALID_INPUT",
                "Either sms_body or code must be provided".to_string(),
            );
        }

        if let Some(ref code) = direct_code {
            if !is_valid_otp_code(code) {
                return error_envelope(
                    msg_id,
                    "INVALID_INPUT",
                    "Verification code must be 4 to 8 alphanumeric characters".to_string(),
                );
            }
        }

        let now = Utc::now();
        let default_ttl = payload
            .expires_minutes
            .unwrap_or(settings.otp_retention_minutes)
            .clamp(1, 60);

        let is_new = match self
            .storage
            .record_message_delivery(
                &msg_id,
                Some(&device.id),
                "otp.received",
                now + Duration::minutes(i64::from(default_ttl)),
            )
            .await
        {
            Ok(inserted) => inserted,
            Err(err) => return error_envelope(msg_id, err.code(), err.to_string()),
        };

        if !is_new {
            return LanEnvelope::response(
                msg_id.clone(),
                LanMessageType::Ack,
                json!({ "message_id": msg_id, "deduplicated": true }),
            );
        }

        let (extracted_code, ttl_minutes, matched_rule_id, brand_from_body) =
            if let Some(body_text) = sms_body.as_deref() {
                let brand = extract_sms_brand(body_text);
                let normalized = NormalizedEmail {
                    uid: 0,
                    uidvalidity: None,
                    folder: "SMS".to_string(),
                    sender_name: brand.clone(),
                    sender_address: if sender.is_empty() {
                        "sms".to_string()
                    } else {
                        sender.clone()
                    },
                    sender_display: brand.clone().unwrap_or_else(|| sender.clone()),
                    subject: brand
                        .as_deref()
                        .map(|b| format!("{b} 短信验证码"))
                        .unwrap_or_else(|| "SMS".to_string()),
                    text_body: body_text.to_string(),
                    received_at: now,
                };

                if let Some((code, ttl, rule_id)) = self
                    .extract_from_sms_body(&normalized, default_ttl, direct_code.as_deref())
                    .await
                {
                    (code, ttl, rule_id, brand)
                } else {
                    tracing::debug!(
                        device_id = %device.id,
                        "Received SMS over LAN with no verification code; acknowledged without creating OTP"
                    );
                    return LanEnvelope::response(
                        msg_id.clone(),
                        LanMessageType::Ack,
                        json!({
                            "message_id": msg_id,
                            "deduplicated": false,
                            "matched": false,
                        }),
                    );
                }
            } else {
                (direct_code.unwrap_or_default(), default_ttl, None, None)
            };

        let ttl_clamped = ttl_minutes.clamp(1, 60);
        let expires_at = now + Duration::minutes(i64::from(ttl_clamped));

        let source_name = payload
            .source_name
            .filter(|s| !s.trim().is_empty())
            .or(brand_from_body)
            .unwrap_or_else(|| device.name.clone());

        let record = match self
            .storage
            .insert_otp_record(CreateOtpRecordInput {
                code: extracted_code,
                source_type: OtpSourceType::Sms,
                source_name,
                sender: if sender.is_empty() {
                    device.name.clone()
                } else {
                    sender
                },
                subject: None,
                received_at: now,
                expires_at,
                email_account_id: None,
                rule_id: matched_rule_id,
            })
            .await
        {
            Ok(r) => r,
            Err(err) => return error_envelope(msg_id, err.code(), err.to_string()),
        };

        self.notification.dispatch_new_otp(&record, &settings);
        tracing::info!(device_id = %device.id, "Extracted and accepted SMS verification code over LAN");

        LanEnvelope::response(
            msg_id.clone(),
            LanMessageType::Ack,
            json!({
                "message_id": msg_id,
                "deduplicated": false,
                "matched": true,
            }),
        )
    }

    async fn extract_from_sms_body(
        &self,
        normalized: &NormalizedEmail,
        default_ttl: u32,
        fallback_code: Option<&str>,
    ) -> Option<(String, u32, Option<String>)> {
        // 1. Saved local rules (exact -> general) take top priority without calling AI.
        if let Some(hit) = self.rules.extract_saved_rules(normalized, default_ttl) {
            if let Some(ref rule_id) = hit.rule_id {
                let _ = self.storage.record_rule_hit(rule_id).await;
            }
            return Some((hit.code, hit.expires_minutes, hit.rule_id));
        }

        // 2. Local built-in heuristic recognizer.
        let heuristic_hit = self.rules.extract_heuristic(normalized, default_ttl);
        let hint = heuristic_hit
            .as_ref()
            .map(|h| h.code.as_str())
            .or(fallback_code);

        // 3. Optional AI self-learning when no saved rule matched and SMS looks OTP-related.
        if heuristic_hit.is_some() || self.rules.email_has_otp_signal(normalized) {
            if let Ok(Some(outcome)) = self
                .ai
                .try_learn_rule(&self.storage, &self.rules, normalized, hint, default_ttl)
                .await
            {
                if outcome.verification.passed {
                    if let Some(code) = outcome.verification.extracted_code {
                        let ttl = outcome.verification.expires_minutes.unwrap_or(default_ttl);
                        let rule_id = outcome.rule.as_ref().map(|r| r.id.clone());
                        return Some((code, ttl, rule_id));
                    }
                }
            }
        }

        // 4. Fallback to built-in heuristic result or client-provided fallback code.
        if let Some(hit) = heuristic_hit {
            return Some((hit.code, hit.expires_minutes, None));
        }
        fallback_code.map(|c| (c.to_string(), default_ttl, None))
    }
}

fn is_valid_otp_code(code: &str) -> bool {
    (4..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn normalize_sms_body(raw: &str) -> String {
    let collapsed: String = raw
        .chars()
        .take(MAX_SMS_BODY_CHARS)
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect();
    collapsed.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_sms_brand(text: &str) -> Option<String> {
    // Match Chinese bracket signature `【品牌】` anywhere in the SMS.
    if let Some(start) = text.find('【') {
        let rest = &text[start + '【'.len_utf8()..];
        if let Some(end) = rest.find('】') {
            let brand = rest[..end].trim();
            if !brand.is_empty() && brand.chars().count() <= 24 {
                return Some(brand.to_string());
            }
        }
    }
    // Match leading ASCII bracket signature `[Brand]`.
    if let Some(rest) = text.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let brand = rest[..end].trim();
            if !brand.is_empty() && brand.chars().count() <= 24 {
                return Some(brand.to_string());
            }
        }
    }
    None
}

fn error_envelope(message_id: String, code: &str, message: String) -> LanEnvelope {
    LanEnvelope::response(
        message_id,
        LanMessageType::Error,
        json!(LanErrorPayload {
            code: code.to_string(),
            message,
        }),
    )
}

#[derive(Debug, Clone)]
pub struct NetworkRuntime {
    node_name: String,
    port: Arc<Mutex<u16>>,
    handle: Arc<Mutex<Option<LanServerHandle>>>,
    last_error: Arc<Mutex<Option<String>>>,
}

impl NetworkRuntime {
    pub fn new(port: u16) -> Self {
        let host = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .unwrap_or_else(|_| format!("Vericode-{}", std::env::consts::OS));

        Self {
            node_name: host,
            port: Arc::new(Mutex::new(port)),
            handle: Arc::new(Mutex::new(None)),
            last_error: Arc::new(Mutex::new(None)),
        }
    }

    pub fn node_name(&self) -> String {
        self.node_name.clone()
    }

    pub fn port(&self) -> u16 {
        self.port.lock().map(|g| *g).unwrap_or(DEFAULT_LAN_PORT)
    }

    pub fn list_interfaces(&self) -> Vec<NetworkInterfaceInfo> {
        list_ipv4_interfaces()
    }

    pub fn status(&self) -> LanServerStatus {
        if let Ok(guard) = self.handle.lock() {
            if let Some(h) = guard.as_ref() {
                return h.status();
            }
        }
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());
        LanServerStatus {
            running: false,
            bind_address: String::new(),
            port: self.port(),
            advertised_ips: Vec::new(),
            mdns_active: false,
            udp_discovery_active: false,
            cert_fingerprint: String::new(),
            last_error,
        }
    }

    pub fn health(&self) -> ModuleHealth {
        let st = self.status();
        ModuleHealth {
            module: "network-engine".to_string(),
            state: if st.running {
                ModuleState::Ready
            } else if st.last_error.is_some() {
                ModuleState::Degraded
            } else {
                ModuleState::Idle
            },
            detail: Some(if st.running {
                format!("wss port {} ({} IPs)", st.port, st.advertised_ips.len())
            } else {
                format!("port {}", st.port)
            }),
        }
    }

    /// Starts or restarts the LAN TLS/WebSocket server using the persisted `AppSettings`.
    pub async fn start_or_restart(
        &self,
        storage: StorageService,
        device_runtime: DeviceRuntime,
        rules: RuleRuntime,
        ai: AiRuntime,
        notification: NotificationRuntime,
    ) -> VericodeResult<LanServerStatus> {
        let settings = storage.get_app_settings().await?;

        // Shut down previous instance before rebinding.
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(prev) = guard.take() {
                prev.shutdown();
            }
        }

        // Preload node certificate fingerprint so handler responses match the live TLS cert.
        let interfaces = list_ipv4_interfaces();
        let advertised: Vec<String> = interfaces
            .iter()
            .filter(|i| !i.is_loopback)
            .map(|i| i.ip.clone())
            .collect();
        let identity = vericode_network_engine::load_or_create_node_tls(
            storage.data_dir(),
            &self.node_name,
            &advertised,
        )?;

        let handler = Arc::new(DesktopLanHandler {
            storage: storage.clone(),
            device_manager: device_runtime.manager(),
            rules,
            ai,
            notification,
            node_name: self.node_name.clone(),
            cert_fingerprint: identity.cert_fingerprint,
        });

        let config = LanServerConfig {
            data_dir: storage.data_dir().to_path_buf(),
            node_name: self.node_name.clone(),
            port: settings.lan_port,
            bind_mode: settings.network_bind_mode,
            bind_value: settings.network_bind_value.clone(),
            enable_discovery: true,
        };

        match start_lan_server(config, handler).await {
            Ok(server_handle) => {
                let st = server_handle.status();
                if let Ok(mut p) = self.port.lock() {
                    *p = st.port;
                }
                if let Ok(mut err_guard) = self.last_error.lock() {
                    *err_guard = None;
                }
                if let Ok(mut guard) = self.handle.lock() {
                    *guard = Some(server_handle);
                }
                Ok(st)
            }
            Err(err) => {
                let msg = err.to_string();
                if let Ok(mut err_guard) = self.last_error.lock() {
                    *err_guard = Some(msg);
                }
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tempfile::tempdir;
    use vericode_core::{
        CodeType, RuleExtractConfig, RuleMatchCondition, RuleStatus, SaveParsingRuleInput,
        PROTOCOL_VERSION,
    };
    use vericode_storage::InMemorySecretStore;

    async fn test_handler() -> (tempfile::TempDir, DesktopLanHandler) {
        let dir = tempdir().expect("tempdir");
        let storage = StorageService::connect_with_secret_store(
            dir.path(),
            Arc::new(InMemorySecretStore::new()),
        )
        .await
        .expect("connect storage");

        let handler = DesktopLanHandler {
            storage,
            device_manager: DeviceManager::new(),
            rules: RuleRuntime::new(),
            ai: AiRuntime::new(),
            notification: NotificationRuntime::new(),
            node_name: "Office-Mac".to_string(),
            cert_fingerprint: "aabbccdd".to_string(),
        };
        (dir, handler)
    }

    #[tokio::test]
    async fn lan_security_full_sms_extraction_dedup_and_revocation() {
        let (_dir, handler) = test_handler().await;
        let now = Utc::now().timestamp();

        // 1. Unpaired device cannot push SMS or OTP.
        let unauth_resp = handler
            .process_message(
                "192.168.1.90",
                LanEnvelope {
                    version: PROTOCOL_VERSION,
                    message_id: "sms-unauth-1".to_string(),
                    device_id: Some("fake-dev".to_string()),
                    token: Some("fake-token".to_string()),
                    msg_type: LanMessageType::OtpReceived,
                    timestamp: now,
                    expires_at: Some(now + 600),
                    payload: json!({
                        "source": "sms",
                        "sender": "10690001",
                        "sms_body": "【云服务】您的登录验证码为：583921，5分钟内有效。"
                    }),
                },
            )
            .await;
        assert_eq!(unauth_resp.msg_type, LanMessageType::Error);
        assert_eq!(unauth_resp.payload["code"], "UNAUTHORIZED");

        // 2. Pair using a one-time 6-digit code; second attempt with same code fails.
        let session = handler
            .device_manager
            .start_pairing_session(
                "Office-Mac".to_string(),
                vec!["192.168.1.50".to_string()],
                18765,
                "aabbccdd".to_string(),
            )
            .expect("start pairing");

        let pair_req = LanEnvelope {
            version: PROTOCOL_VERSION,
            message_id: "pair-req-1".to_string(),
            device_id: None,
            token: None,
            msg_type: LanMessageType::PairRequest,
            timestamp: now,
            expires_at: None,
            payload: json!({
                "pairing_code": session.pairing_code,
                "device_name": "Pixel 9",
                "platform": "android"
            }),
        };
        let pair_resp = handler.process_message("192.168.1.90", pair_req).await;
        assert_eq!(pair_resp.msg_type, LanMessageType::PairResponse);
        let device_id = pair_resp.payload["device_id"].as_str().unwrap().to_string();
        let device_token = pair_resp.payload["device_token"].as_str().unwrap().to_string();

        // Reuse of the consumed one-time pairing code must fail.
        let pair_reuse = handler
            .process_message(
                "192.168.1.91",
                LanEnvelope {
                    version: PROTOCOL_VERSION,
                    message_id: "pair-req-2".to_string(),
                    device_id: None,
                    token: None,
                    msg_type: LanMessageType::PairRequest,
                    timestamp: now,
                    expires_at: None,
                    payload: json!({
                        "pairing_code": session.pairing_code,
                        "device_name": "Rogue Phone",
                        "platform": "android"
                    }),
                },
            )
            .await;
        assert_eq!(pair_reuse.msg_type, LanMessageType::Error);
        assert_eq!(pair_reuse.payload["code"], "UNAUTHORIZED");

        // 3. Forward full SMS body -> desktop extracts code, brand name, and TTL automatically.
        let sms_env = LanEnvelope {
            version: PROTOCOL_VERSION,
            message_id: "sms-full-1".to_string(),
            device_id: Some(device_id.clone()),
            token: Some(device_token.clone()),
            msg_type: LanMessageType::OtpReceived,
            timestamp: now,
            expires_at: Some(now + 600),
            payload: json!({
                "source": "sms",
                "sender": "10690001",
                "sms_body": "【云服务】您的登录验证码为：583921，5分钟内有效，请勿泄露。"
            }),
        };
        let ack = handler.process_message("192.168.1.90", sms_env.clone()).await;
        assert_eq!(ack.msg_type, LanMessageType::Ack);
        assert_eq!(ack.payload["deduplicated"], false);
        assert_eq!(ack.payload["matched"], true);

        let otps = handler.storage.list_active_otp_records(10).await.unwrap();
        assert_eq!(otps.len(), 1);
        assert_eq!(otps[0].code, "583921");
        assert_eq!(otps[0].source_name, "云服务");
        assert_eq!(otps[0].sender, "10690001");

        // 4. Duplicate message_id is idempotently deduplicated.
        let dup_ack = handler.process_message("192.168.1.90", sms_env).await;
        assert_eq!(dup_ack.msg_type, LanMessageType::Ack);
        assert_eq!(dup_ack.payload["deduplicated"], true);
        assert_eq!(handler.storage.list_active_otp_records(10).await.unwrap().len(), 1);

        // 5. Non-OTP full SMS is acknowledged with matched=false and does not create an OTP record.
        let marketing_ack = handler
            .process_message(
                "192.168.1.90",
                LanEnvelope {
                    version: PROTOCOL_VERSION,
                    message_id: "sms-marketing-1".to_string(),
                    device_id: Some(device_id.clone()),
                    token: Some(device_token.clone()),
                    msg_type: LanMessageType::OtpReceived,
                    timestamp: now,
                    expires_at: Some(now + 600),
                    payload: json!({
                        "source": "sms",
                        "sender": "10690009",
                        "sms_body": "【商城】您的订单号202603149981已发货，实付￥199.00，客服13800138000。"
                    }),
                },
            )
            .await;
        assert_eq!(marketing_ack.msg_type, LanMessageType::Ack);
        assert_eq!(marketing_ack.payload["matched"], false);
        assert_eq!(handler.storage.list_active_otp_records(10).await.unwrap().len(), 1);

        // 6. Saved desktop parsing rule works seamlessly on forwarded SMS full bodies.
        let saved_rule = handler
            .storage
            .save_parsing_rule(SaveParsingRuleInput {
                id: None,
                rule_name: "custom_sms_bank".to_string(),
                source_label: "95588".to_string(),
                match_cond: RuleMatchCondition {
                    sender_pattern: Some("95588".to_string()),
                    subject_pattern: None,
                    body_anchors: vec!["交易确认码".to_string()],
                },
                extract: RuleExtractConfig {
                    pattern: r"交易确认码[:：]?\s*(\d{6})".to_string(),
                    capture_group: 1,
                    code_type: CodeType::Numeric,
                    code_length: Some(6),
                },
                expires_minutes: Some(4),
                confidence: 0.98,
                status: RuleStatus::Enabled,
                created_source: "manual".to_string(),
            })
            .await
            .expect("save sms rule");
        handler.rules.reload_from_storage(&handler.storage).await;

        let rule_sms_ack = handler
            .process_message(
                "192.168.1.90",
                LanEnvelope {
                    version: PROTOCOL_VERSION,
                    message_id: "sms-rule-1".to_string(),
                    device_id: Some(device_id.clone()),
                    token: Some(device_token.clone()),
                    msg_type: LanMessageType::OtpReceived,
                    timestamp: now,
                    expires_at: Some(now + 600),
                    payload: json!({
                        "source": "sms",
                        "sender": "95588",
                        "sms_body": "【示例银行】本次交易确认码：774102，参考号 112233。"
                    }),
                },
            )
            .await;
        assert_eq!(rule_sms_ack.msg_type, LanMessageType::Ack);
        assert_eq!(rule_sms_ack.payload["matched"], true);

        let updated_otps = handler.storage.list_active_otp_records(10).await.unwrap();
        assert_eq!(updated_otps.len(), 2);
        assert_eq!(updated_otps[0].code, "774102");
        assert_eq!(updated_otps[0].rule_id.as_deref(), Some(saved_rule.id.as_str()));

        // 7. Muting device receive permission blocks delivery with DEVICE_DISABLED.
        handler
            .storage
            .set_device_allow_receive(&device_id, false)
            .await
            .expect("disable device");
        let disabled_resp = handler
            .process_message(
                "192.168.1.90",
                LanEnvelope {
                    version: PROTOCOL_VERSION,
                    message_id: "sms-disabled-1".to_string(),
                    device_id: Some(device_id.clone()),
                    token: Some(device_token.clone()),
                    msg_type: LanMessageType::OtpReceived,
                    timestamp: now,
                    expires_at: Some(now + 600),
                    payload: json!({
                        "source": "sms",
                        "sender": "10690001",
                        "sms_body": "验证码：112233"
                    }),
                },
            )
            .await;
        assert_eq!(disabled_resp.msg_type, LanMessageType::Error);
        assert_eq!(disabled_resp.payload["code"], "DEVICE_DISABLED");

        // 8. Revoking device permanently invalidates its token.
        handler
            .storage
            .revoke_and_delete_device(&device_id)
            .await
            .expect("revoke device");
        let revoked_resp = handler
            .process_message(
                "192.168.1.90",
                LanEnvelope {
                    version: PROTOCOL_VERSION,
                    message_id: "sms-revoked-1".to_string(),
                    device_id: Some(device_id),
                    token: Some(device_token),
                    msg_type: LanMessageType::OtpReceived,
                    timestamp: now,
                    expires_at: Some(now + 600),
                    payload: json!({
                        "source": "sms",
                        "sender": "10690001",
                        "sms_body": "验证码：445566"
                    }),
                },
            )
            .await;
        assert_eq!(revoked_resp.msg_type, LanMessageType::Error);
        assert_eq!(revoked_resp.payload["code"], "UNAUTHORIZED");
    }
}

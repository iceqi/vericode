pub mod error;
pub mod models;
pub mod protocol;
pub mod totp;

pub use error::{ErrorEnvelope, Redacted, VericodeError, VericodeResult};
pub use models::{
    AiConnectionTestInput, AiConnectionTestResult, AiLearningLogEntry, AiLearningStats, AiProvider,
    AiProviderKind, AppBootstrapInfo, AppSettings, CodeType, CreateAiProviderInput,
    CreateEmailAccountInput, CreateOtpRecordInput, CreateTotpAccountInput, EmailAccount,
    EmailConnectionTestInput, EmailConnectionTestResult, EmailCursor, EmailProxyMode,
    EmailSecurityMode, EmailSyncStatus, LanServerStatus, LearnRuleFromSampleInput,
    LearnRuleOutcome, LocalParsingRule, LogLevel, ModuleHealth, ModuleState, NetworkBindMode,
    NetworkInterfaceInfo, NormalizedEmail, OtpRecord, OtpSourceType, PairedDevice,
    PairingSessionInfo, ParsingRuleSummary, ParsingRuleVersion, RuleExtractConfig,
    RuleMatchCondition, RuleStatus, RuleVerificationReport, SaveParsingRuleInput,
    TestParsingRuleInput, TotpAccount, UpdateAiProviderInput, UpdateAppSettingsInput,
    UpdateEmailAccountInput, UpdateTotpAccountInput,
};
pub use protocol::{
    AckPayload, LanEnvelope, LanErrorPayload, LanMessageType, OtpReceivedPayload,
    PairRequestPayload, PairResponsePayload, UdpDiscoveryBeacon, MAX_CLOCK_DRIFT_SECS,
    MAX_LAN_MESSAGE_BYTES, MDNS_SERVICE_TYPE, PROTOCOL_VERSION, UDP_DISCOVERY_PORT,
};
pub use totp::{
    decode_base32, generate_hotp, generate_totp, normalize_base32_secret, try_parse_otpauth_uri,
    ParsedTotpUri, TotpAlgorithm,
};

pub const DEFAULT_LAN_PORT: u16 = 18765;
pub const DEFAULT_OTP_TTL_MINUTES: u32 = 10;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_envelope_preserves_stable_code_and_retryability() {
        let err = VericodeError::Network("connection reset".to_string());
        let env = err.to_envelope();
        assert_eq!(env.code, "NETWORK_ERROR");
        assert!(env.retryable);
        assert!(env.message.contains("connection reset"));

        let json = serde_json::to_string(&env).expect("serialize ErrorEnvelope");
        let decoded: ErrorEnvelope = serde_json::from_str(&json).expect("deserialize ErrorEnvelope");
        assert_eq!(decoded, env);

        let invalid = VericodeError::InvalidInput("empty host".to_string());
        let invalid_env = ErrorEnvelope::from(invalid);
        assert_eq!(invalid_env.code, "INVALID_INPUT");
        assert!(!invalid_env.retryable);
    }

    #[test]
    fn redacted_wrapper_never_prints_secret_value() {
        let secret = Redacted::new("sk-live-super-secret-123456");
        assert_eq!(format!("{secret}"), "[REDACTED]");
        assert_eq!(format!("{secret:?}"), "[REDACTED]");
        assert_eq!(*secret.expose(), "sk-live-super-secret-123456");
    }

    #[test]
    fn email_input_debug_redacts_password() {
        let input = CreateEmailAccountInput {
            name: "Work".to_string(),
            email_address: "user@example.com".to_string(),
            imap_host: "imap.example.com".to_string(),
            imap_port: 993,
            security_mode: EmailSecurityMode::Tls,
            proxy_mode: EmailProxyMode::None,
            proxy_host: None,
            proxy_port: None,
            username: "user@example.com".to_string(),
            password: "super-secret-app-password".to_string(),
            enabled: true,
        };
        let debug = format!("{input:?}");
        assert!(!debug.contains("super-secret-app-password"));
        assert!(debug.contains("[REDACTED]"));
    }
}

use crate::error::Redacted;
use crate::totp::TotpAlgorithm;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Source channel of a verification code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OtpSourceType {
    Email,
    Sms,
}

/// Lifecycle status of a local parsing rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleStatus {
    PendingReview,
    Enabled,
    Disabled,
}

/// Supported AI provider categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    OpenAiCompatible,
    Ollama,
}

/// Transport security mode for IMAP connections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailSecurityMode {
    Tls,
    StartTls,
    None,
}

impl EmailSecurityMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tls => "tls",
            Self::StartTls => "start_tls",
            Self::None => "none",
        }
    }

    pub fn from_db_str(value: &str) -> Self {
        match value {
            "start_tls" => Self::StartTls,
            "none" => Self::None,
            _ => Self::Tls,
        }
    }
}

/// Optional per-mailbox proxy mode for connecting to IMAP servers (e.g. Gmail/Outlook).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailProxyMode {
    #[default]
    None,
    Http,
    Socks5,
}

impl EmailProxyMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Http => "http",
            Self::Socks5 => "socks5",
        }
    }

    pub fn from_db_str(value: &str) -> Self {
        match value {
            "http" => Self::Http,
            "socks5" => Self::Socks5,
            _ => Self::None,
        }
    }
}

/// Per-mailbox background listener status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailSyncStatus {
    Idle,
    Connecting,
    Listening,
    Polling,
    Error,
    Disabled,
}

impl EmailSyncStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Connecting => "connecting",
            Self::Listening => "listening",
            Self::Polling => "polling",
            Self::Error => "error",
            Self::Disabled => "disabled",
        }
    }

    pub fn from_db_str(value: &str) -> Self {
        match value {
            "connecting" => Self::Connecting,
            "listening" => Self::Listening,
            "polling" => Self::Polling,
            "error" => Self::Error,
            "disabled" => Self::Disabled,
            _ => Self::Idle,
        }
    }
}

/// Safe public view of an email account (never includes password or keychain secret ref).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailAccount {
    pub id: String,
    pub name: String,
    pub email_address: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub security_mode: EmailSecurityMode,
    pub proxy_mode: EmailProxyMode,
    pub proxy_host: Option<String>,
    pub proxy_port: Option<u16>,
    pub username: String,
    pub has_password: bool,
    pub enabled: bool,
    pub listen_status: EmailSyncStatus,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Input payload for creating a new email account. Password is redacted in Debug logs.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateEmailAccountInput {
    pub name: String,
    pub email_address: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub security_mode: EmailSecurityMode,
    #[serde(default)]
    pub proxy_mode: EmailProxyMode,
    #[serde(default)]
    pub proxy_host: Option<String>,
    #[serde(default)]
    pub proxy_port: Option<u16>,
    pub username: String,
    pub password: String,
    pub enabled: bool,
}

impl fmt::Debug for CreateEmailAccountInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateEmailAccountInput")
            .field("name", &self.name)
            .field("email_address", &self.email_address)
            .field("imap_host", &self.imap_host)
            .field("imap_port", &self.imap_port)
            .field("security_mode", &self.security_mode)
            .field("proxy_mode", &self.proxy_mode)
            .field("proxy_host", &self.proxy_host)
            .field("proxy_port", &self.proxy_port)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("enabled", &self.enabled)
            .finish()
    }
}

/// Input payload for updating an existing email account.
/// Leaving `password` as `None` or empty preserves the stored OS credential.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEmailAccountInput {
    pub id: String,
    pub name: String,
    pub email_address: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub security_mode: EmailSecurityMode,
    #[serde(default)]
    pub proxy_mode: EmailProxyMode,
    #[serde(default)]
    pub proxy_host: Option<String>,
    #[serde(default)]
    pub proxy_port: Option<u16>,
    pub username: String,
    pub password: Option<String>,
    pub enabled: bool,
}

impl fmt::Debug for UpdateEmailAccountInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateEmailAccountInput")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("email_address", &self.email_address)
            .field("imap_host", &self.imap_host)
            .field("imap_port", &self.imap_port)
            .field("security_mode", &self.security_mode)
            .field("proxy_mode", &self.proxy_mode)
            .field("proxy_host", &self.proxy_host)
            .field("proxy_port", &self.proxy_port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .field("enabled", &self.enabled)
            .finish()
    }
}

/// Network interface binding strategy for the LAN service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkBindMode {
    Auto,
    AllIpv4,
    Interface,
    ManualIp,
}

impl NetworkBindMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::AllIpv4 => "all_ipv4",
            Self::Interface => "interface",
            Self::ManualIp => "manual_ip",
        }
    }

    pub fn from_db_str(value: &str) -> Self {
        match value {
            "all_ipv4" => Self::AllIpv4,
            "interface" => Self::Interface,
            "manual_ip" => Self::ManualIp,
            _ => Self::Auto,
        }
    }
}

/// Local diagnostic log verbosity level (never logs sensitive credentials or OTPs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
}

impl LogLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
        }
    }

    pub fn from_db_str(value: &str) -> Self {
        match value {
            "error" => Self::Error,
            "warn" => Self::Warn,
            "debug" => Self::Debug,
            _ => Self::Info,
        }
    }
}

/// Persisted desktop application settings stored in local SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub auto_launch: bool,
    pub notifications_enabled: bool,
    pub popup_enabled: bool,
    pub sound_enabled: bool,
    pub notch_hud_enabled: bool,
    pub otp_retention_minutes: u32,
    pub lan_port: u16,
    pub network_bind_mode: NetworkBindMode,
    pub network_bind_value: Option<String>,
    pub log_level: LogLevel,
    pub data_dir: String,
}

/// Editable fields for updating persisted application settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAppSettingsInput {
    pub auto_launch: bool,
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub popup_enabled: bool,
    #[serde(default = "default_true")]
    pub sound_enabled: bool,
    #[serde(default = "default_true")]
    pub notch_hud_enabled: bool,
    pub otp_retention_minutes: u32,
    pub lan_port: u16,
    pub network_bind_mode: NetworkBindMode,
    pub network_bind_value: Option<String>,
    pub log_level: LogLevel,
}

fn default_true() -> bool {
    true
}

/// Runtime health status for a single backend module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleHealth {
    pub module: String,
    pub state: ModuleState,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleState {
    Ready,
    Idle,
    Degraded,
    Stopped,
}

/// Snapshot returned by the desktop health-check IPC command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppBootstrapInfo {
    pub app_name: String,
    pub app_version: String,
    pub platform: String,
    pub arch: String,
    pub has_notch: bool,
    pub lan_default_port: u16,
    pub otp_default_ttl_minutes: u32,
    pub server_time_utc: DateTime<Utc>,
    pub modules: Vec<ModuleHealth>,
}

/// Normalized, transient representation of an incoming email used for rule extraction.
/// Full body is kept in memory only and must not be persisted long-term.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedEmail {
    pub uid: u32,
    pub uidvalidity: Option<u32>,
    pub folder: String,
    pub sender_name: Option<String>,
    pub sender_address: String,
    pub sender_display: String,
    pub subject: String,
    pub text_body: String,
    pub received_at: DateTime<Utc>,
}

impl fmt::Debug for NormalizedEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NormalizedEmail")
            .field("uid", &self.uid)
            .field("uidvalidity", &self.uidvalidity)
            .field("folder", &self.folder)
            .field("sender_address", &self.sender_address)
            .field("subject_len", &self.subject.len())
            .field("text_body_len", &self.text_body.len())
            .field("received_at", &self.received_at)
            .finish()
    }
}

/// Persisted IMAP UIDVALIDITY / UID processing cursor for deduplication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailCursor {
    pub account_id: String,
    pub folder: String,
    pub uidvalidity: Option<u32>,
    pub last_uid: u32,
    pub updated_at: DateTime<Utc>,
}

/// Short-lived verification code record stored in local SQLite.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtpRecord {
    pub id: String,
    pub code: String,
    pub source_type: OtpSourceType,
    pub source_name: String,
    pub sender: String,
    pub subject: Option<String>,
    pub received_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub copied: bool,
    pub email_account_id: Option<String>,
    pub rule_id: Option<String>,
}

impl fmt::Debug for OtpRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OtpRecord")
            .field("id", &self.id)
            .field("code", &"[REDACTED]")
            .field("source_type", &self.source_type)
            .field("source_name", &self.source_name)
            .field("sender", &self.sender)
            .field("expires_at", &self.expires_at)
            .field("copied", &self.copied)
            .finish()
    }
}

/// Input payload for persisting a newly recognized verification code.
#[derive(Clone)]
pub struct CreateOtpRecordInput {
    pub code: String,
    pub source_type: OtpSourceType,
    pub source_name: String,
    pub sender: String,
    pub subject: Option<String>,
    pub received_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub email_account_id: Option<String>,
    pub rule_id: Option<String>,
}

impl fmt::Debug for CreateOtpRecordInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateOtpRecordInput")
            .field("code", &"[REDACTED]")
            .field("source_type", &self.source_type)
            .field("source_name", &self.source_name)
            .field("sender", &self.sender)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Input payload for testing an IMAP connection (either unsaved form values or saved account ID).
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailConnectionTestInput {
    pub account_id: Option<String>,
    pub imap_host: Option<String>,
    pub imap_port: Option<u16>,
    pub security_mode: Option<EmailSecurityMode>,
    #[serde(default)]
    pub proxy_mode: Option<EmailProxyMode>,
    #[serde(default)]
    pub proxy_host: Option<String>,
    #[serde(default)]
    pub proxy_port: Option<u16>,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl fmt::Debug for EmailConnectionTestInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmailConnectionTestInput")
            .field("account_id", &self.account_id)
            .field("imap_host", &self.imap_host)
            .field("imap_port", &self.imap_port)
            .field("security_mode", &self.security_mode)
            .field("proxy_mode", &self.proxy_mode)
            .field("proxy_host", &self.proxy_host)
            .field("proxy_port", &self.proxy_port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}

/// Result returned by an IMAP connection test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailConnectionTestResult {
    pub ok: bool,
    pub supports_idle: bool,
    pub mailbox_exists: u32,
    pub latency_ms: u64,
    pub message: String,
}

/// Allowed verification code character types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeType {
    Numeric,
    Alphanumeric,
}

/// Match constraints for a structured local parsing rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleMatchCondition {
    pub sender_pattern: Option<String>,
    pub subject_pattern: Option<String>,
    #[serde(default)]
    pub body_anchors: Vec<String>,
}

/// Extraction instructions for a structured local parsing rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleExtractConfig {
    pub pattern: String,
    #[serde(default = "default_capture_group")]
    pub capture_group: usize,
    #[serde(default = "default_code_type")]
    pub code_type: CodeType,
    pub code_length: Option<u8>,
}

fn default_capture_group() -> usize {
    1
}

fn default_code_type() -> CodeType {
    CodeType::Alphanumeric
}

/// Executable local parsing rule loaded into the rule engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalParsingRule {
    pub id: String,
    pub rule_name: String,
    pub version: u32,
    pub match_cond: RuleMatchCondition,
    pub extract: RuleExtractConfig,
    pub expires_minutes: Option<u32>,
    pub confidence: f32,
    pub enabled: bool,
}

impl LocalParsingRule {
    /// Rules with a sender or subject constraint are evaluated ahead of generic body-only rules.
    pub fn is_exact(&self) -> bool {
        self.match_cond
            .sender_pattern
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || self
                .match_cond
                .subject_pattern
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }
}

impl AiProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "open_ai_compatible",
            Self::Ollama => "ollama",
        }
    }

    pub fn from_db_str(value: &str) -> Self {
        match value {
            "ollama" => Self::Ollama,
            _ => Self::OpenAiCompatible,
        }
    }
}

impl RuleStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PendingReview => "pending_review",
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
        }
    }

    pub fn from_db_str(value: &str) -> Self {
        match value {
            "enabled" => Self::Enabled,
            "disabled" => Self::Disabled,
            _ => Self::PendingReview,
        }
    }
}

/// Safe public view of an AI provider (API key is never returned to the frontend).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProvider {
    pub id: String,
    pub name: String,
    pub kind: AiProviderKind,
    pub base_url: String,
    pub has_api_key: bool,
    pub model: String,
    pub timeout_secs: u32,
    pub max_retries: u32,
    pub enabled: bool,
    pub auto_learn: bool,
    pub auto_enable_rule: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Input payload for creating an AI provider. API key is redacted in Debug logs.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAiProviderInput {
    pub name: String,
    pub kind: AiProviderKind,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub timeout_secs: u32,
    pub max_retries: u32,
    pub enabled: bool,
    pub auto_learn: bool,
    pub auto_enable_rule: bool,
}

impl fmt::Debug for CreateAiProviderInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateAiProviderInput")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("model", &self.model)
            .field("timeout_secs", &self.timeout_secs)
            .field("max_retries", &self.max_retries)
            .field("enabled", &self.enabled)
            .field("auto_learn", &self.auto_learn)
            .field("auto_enable_rule", &self.auto_enable_rule)
            .finish()
    }
}

/// Input payload for updating an AI provider. Leaving `api_key` empty keeps existing keychain secret.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAiProviderInput {
    pub id: String,
    pub name: String,
    pub kind: AiProviderKind,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub timeout_secs: u32,
    pub max_retries: u32,
    pub enabled: bool,
    pub auto_learn: bool,
    pub auto_enable_rule: bool,
}

impl fmt::Debug for UpdateAiProviderInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateAiProviderInput")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("model", &self.model)
            .field("enabled", &self.enabled)
            .finish()
    }
}

/// Input payload for testing an AI provider connection (saved or unsaved form values).
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConnectionTestInput {
    pub provider_id: Option<String>,
    pub kind: Option<AiProviderKind>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model: Option<String>,
    pub timeout_secs: Option<u32>,
}

impl fmt::Debug for AiConnectionTestInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiConnectionTestInput")
            .field("provider_id", &self.provider_id)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("model", &self.model)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConnectionTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub model: String,
    pub message: String,
}

/// Persisted parsing rule summary including its current version configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsingRuleSummary {
    pub id: String,
    pub rule_name: String,
    pub source_label: String,
    pub sender_pattern: Option<String>,
    pub status: RuleStatus,
    pub current_version: u32,
    pub hit_count: u64,
    pub fail_count: u64,
    pub learn_count: u64,
    pub last_hit_at: Option<DateTime<Utc>>,
    pub created_source: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub match_cond: RuleMatchCondition,
    pub extract: RuleExtractConfig,
    pub expires_minutes: Option<u32>,
    pub confidence: f32,
}

/// Immutable version snapshot of a parsing rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsingRuleVersion {
    pub id: String,
    pub rule_id: String,
    pub version: u32,
    pub match_cond: RuleMatchCondition,
    pub extract: RuleExtractConfig,
    pub expires_minutes: Option<u32>,
    pub confidence: f32,
    pub created_source: String,
    pub created_at: DateTime<Utc>,
}

/// Input to create a new parsing rule or append a new version to an existing rule.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveParsingRuleInput {
    pub id: Option<String>,
    pub rule_name: String,
    pub source_label: String,
    pub status: RuleStatus,
    pub match_cond: RuleMatchCondition,
    pub extract: RuleExtractConfig,
    pub expires_minutes: Option<u32>,
    pub confidence: f32,
    pub created_source: String,
}

/// Input to test a rule (saved or draft) against a sample email.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestParsingRuleInput {
    pub rule_id: Option<String>,
    pub rule_name: Option<String>,
    pub match_cond: Option<RuleMatchCondition>,
    pub extract: Option<RuleExtractConfig>,
    pub expires_minutes: Option<u32>,
    pub confidence: Option<f32>,
    pub sender: String,
    pub subject: String,
    pub body: String,
}

/// Structured verification & backtest report returned by local rule validator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleVerificationReport {
    pub passed: bool,
    pub extracted_code: Option<String>,
    pub candidate_count: usize,
    pub expires_minutes: Option<u32>,
    pub auto_enable_eligible: bool,
    pub issues: Vec<String>,
}

/// Input for interactively running the AI rule-learning pipeline on a sample email.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnRuleFromSampleInput {
    pub sender: String,
    pub subject: String,
    pub body: String,
}

/// Outcome of an AI learning attempt against a sample email.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnRuleOutcome {
    pub rule: Option<ParsingRuleSummary>,
    pub verification: RuleVerificationReport,
    pub status: String,
    pub message: String,
}

/// Audit log row for an AI rule-learning invocation (contains no raw email body or OTP code).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiLearningLogEntry {
    pub id: String,
    pub provider_id: Option<String>,
    pub rule_id: Option<String>,
    pub rule_version: Option<u32>,
    pub sender_summary: String,
    pub status: String,
    pub error_code: Option<String>,
    pub latency_ms: Option<i64>,
    pub created_at: DateTime<Utc>,
}

/// Aggregated AI and local-rule effectiveness statistics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiLearningStats {
    pub total_ai_calls: u64,
    pub rules_generated_success: u64,
    pub rules_validation_failed: u64,
    pub local_rule_hits: u64,
    pub ai_fallback_calls: u64,
    pub ai_success_rate: f64,
    pub local_hit_rate: f64,
}

/// Safe public view of a paired mobile device (never exposes raw device token or hash).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub last_ip: Option<String>,
    pub allow_receive: bool,
    pub online: bool,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Active one-time pairing session shown to the user (as 6-digit code and QR payload).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingSessionInfo {
    pub pairing_code: String,
    pub expires_at: DateTime<Utc>,
    pub node_name: String,
    pub ip_addresses: Vec<String>,
    pub port: u16,
    pub cert_fingerprint: String,
    pub qr_payload: String,
}

/// Local IPv4 network interface available for LAN binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInterfaceInfo {
    pub name: String,
    pub ip: String,
    pub is_loopback: bool,
}

/// Live runtime status of the desktop LAN server and discovery beacons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanServerStatus {
    pub running: bool,
    pub bind_address: String,
    pub port: u16,
    pub advertised_ips: Vec<String>,
    pub mdns_active: bool,
    pub udp_discovery_active: bool,
    pub cert_fingerprint: String,
    pub last_error: Option<String>,
}

/// Safe public view of a Google Authenticator / RFC 6238 TOTP account.
/// The underlying Base32 secret stays exclusively in OS credential storage and is never returned here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotpAccount {
    pub id: String,
    pub name: String,
    pub issuer: String,
    pub account_name: String,
    pub digits: u8,
    pub period_secs: u32,
    pub algorithm: TotpAlgorithm,
    pub has_secret: bool,
    pub current_code: Option<String>,
    pub remaining_secs: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Input payload for creating a Google Authenticator / TOTP account.
/// Accepts either a raw Base32 key (e.g. 16-char Google key) or an `otpauth://totp/...` URI.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTotpAccountInput {
    pub name: String,
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub account_name: String,
    pub secret: String,
    #[serde(default = "default_totp_digits")]
    pub digits: u8,
    #[serde(default = "default_totp_period")]
    pub period_secs: u32,
    #[serde(default)]
    pub algorithm: TotpAlgorithm,
}

impl fmt::Debug for CreateTotpAccountInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateTotpAccountInput")
            .field("name", &self.name)
            .field("issuer", &self.issuer)
            .field("account_name", &self.account_name)
            .field("secret", &Redacted::new(&self.secret))
            .field("digits", &self.digits)
            .field("period_secs", &self.period_secs)
            .field("algorithm", &self.algorithm)
            .finish()
    }
}

/// Input payload for updating a TOTP account (optional secret rotation).
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTotpAccountInput {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub account_name: String,
    pub secret: Option<String>,
    #[serde(default = "default_totp_digits")]
    pub digits: u8,
    #[serde(default = "default_totp_period")]
    pub period_secs: u32,
    #[serde(default)]
    pub algorithm: TotpAlgorithm,
}

impl fmt::Debug for UpdateTotpAccountInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateTotpAccountInput")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("issuer", &self.issuer)
            .field("account_name", &self.account_name)
            .field("secret", &self.secret.as_ref().map(|_| "[REDACTED]"))
            .field("digits", &self.digits)
            .field("period_secs", &self.period_secs)
            .field("algorithm", &self.algorithm)
            .finish()
    }
}

fn default_totp_digits() -> u8 {
    6
}

fn default_totp_period() -> u32 {
    30
}

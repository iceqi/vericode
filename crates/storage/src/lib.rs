pub mod ai_providers;
pub mod cursors;
pub mod devices;
pub mod email_accounts;
pub mod otp_records;
pub mod parsing_rules;
pub mod secrets;
pub mod settings;
pub mod totp_accounts;

pub use secrets::{InMemorySecretStore, KeyringSecretStore, SecretStore, DEFAULT_KEYRING_SERVICE};

use chrono::{DateTime, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use vericode_core::{
    AiLearningLogEntry, AiLearningStats, AiProvider, AppSettings, CreateAiProviderInput,
    CreateEmailAccountInput, CreateOtpRecordInput, CreateTotpAccountInput, EmailAccount,
    EmailCursor, EmailSyncStatus, LocalParsingRule, ModuleHealth, ModuleState, OtpRecord,
    PairedDevice, ParsingRuleSummary, ParsingRuleVersion, Redacted, RuleStatus,
    SaveParsingRuleInput, TotpAccount, UpdateAiProviderInput, UpdateAppSettingsInput,
    UpdateEmailAccountInput, UpdateTotpAccountInput, VericodeError, VericodeResult,
};

/// Local SQLite + SQLx storage service paired with an OS credential store.
#[derive(Clone)]
pub struct StorageService {
    pool: SqlitePool,
    db_path: PathBuf,
    data_dir: PathBuf,
    secrets: Arc<dyn SecretStore>,
}

impl std::fmt::Debug for StorageService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageService")
            .field("db_path", &self.db_path)
            .field("data_dir", &self.data_dir)
            .finish()
    }
}

impl StorageService {
    /// Connects to `<data_dir>/vericode.db`, applies SQLx migrations, and binds the OS keyring.
    pub async fn connect(data_dir: impl AsRef<Path>) -> VericodeResult<Self> {
        Self::connect_with_secret_store(data_dir, Arc::new(KeyringSecretStore::default())).await
    }

    /// Connects with an injected `SecretStore` implementation (used in automated tests).
    pub async fn connect_with_secret_store(
        data_dir: impl AsRef<Path>,
        secrets: Arc<dyn SecretStore>,
    ) -> VericodeResult<Self> {
        let data_dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&data_dir).map_err(|err| {
            VericodeError::Storage(format!("Failed to prepare local data directory: {err}"))
        })?;

        let db_path = data_dir.join("vericode.db");
        let options = SqliteConnectOptions::new()
            .filename(&db_path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .map_err(|err| {
                VericodeError::Storage(format!("Failed to open SQLite database: {err}"))
            })?;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|err| {
                VericodeError::Storage(format!("Failed to run database migrations: {err}"))
            })?;

        tracing::info!(db_path = %db_path.display(), "SQLite storage initialized");

        Ok(Self {
            pool,
            db_path,
            data_dir,
            secrets,
        })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub async fn close(self) {
        self.pool.close().await;
    }

    pub fn health(&self) -> ModuleHealth {
        ModuleHealth {
            module: "storage".to_string(),
            state: ModuleState::Ready,
            detail: Some("sqlite + keyring connected".to_string()),
        }
    }

    pub async fn get_app_settings(&self) -> VericodeResult<AppSettings> {
        settings::load_app_settings(&self.pool, &self.data_dir.to_string_lossy()).await
    }

    pub async fn update_app_settings(
        &self,
        input: UpdateAppSettingsInput,
    ) -> VericodeResult<AppSettings> {
        settings::save_app_settings(&self.pool, &self.data_dir.to_string_lossy(), input).await
    }

    pub async fn list_email_accounts(&self) -> VericodeResult<Vec<EmailAccount>> {
        email_accounts::list_email_accounts(&self.pool, self.secrets.as_ref()).await
    }

    pub async fn create_email_account(
        &self,
        input: CreateEmailAccountInput,
    ) -> VericodeResult<EmailAccount> {
        email_accounts::create_email_account(&self.pool, self.secrets.as_ref(), input).await
    }

    pub async fn update_email_account(
        &self,
        input: UpdateEmailAccountInput,
    ) -> VericodeResult<EmailAccount> {
        email_accounts::update_email_account(&self.pool, self.secrets.as_ref(), input).await
    }

    pub async fn set_email_account_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> VericodeResult<EmailAccount> {
        email_accounts::set_email_account_enabled(&self.pool, self.secrets.as_ref(), id, enabled)
            .await
    }

    pub async fn delete_email_account(&self, id: &str) -> VericodeResult<()> {
        email_accounts::delete_email_account(&self.pool, self.secrets.as_ref(), id).await
    }

    pub async fn get_email_account(&self, id: &str) -> VericodeResult<EmailAccount> {
        email_accounts::get_email_account(&self.pool, self.secrets.as_ref(), id).await
    }

    pub async fn update_email_listen_status(
        &self,
        id: &str,
        status: EmailSyncStatus,
        last_error: Option<&str>,
    ) -> VericodeResult<()> {
        email_accounts::update_email_listen_status(&self.pool, id, status, last_error).await
    }

    pub async fn read_email_password(&self, id: &str) -> VericodeResult<Redacted<String>> {
        email_accounts::read_email_password(&self.pool, self.secrets.as_ref(), id).await
    }

    pub async fn get_email_cursor(
        &self,
        account_id: &str,
        folder: &str,
    ) -> VericodeResult<Option<EmailCursor>> {
        cursors::get_email_cursor(&self.pool, account_id, folder).await
    }

    pub async fn upsert_email_cursor(
        &self,
        account_id: &str,
        folder: &str,
        uidvalidity: Option<u32>,
        last_uid: u32,
    ) -> VericodeResult<EmailCursor> {
        cursors::upsert_email_cursor(&self.pool, account_id, folder, uidvalidity, last_uid).await
    }

    pub async fn insert_otp_record(&self, input: CreateOtpRecordInput) -> VericodeResult<OtpRecord> {
        otp_records::insert_otp_record(&self.pool, input).await
    }

    pub async fn list_active_otp_records(&self, limit: i64) -> VericodeResult<Vec<OtpRecord>> {
        otp_records::list_active_otp_records(&self.pool, Utc::now(), limit).await
    }

    pub async fn mark_otp_copied(&self, id: &str) -> VericodeResult<()> {
        otp_records::mark_otp_copied(&self.pool, id).await
    }

    pub async fn get_otp_record(&self, id: &str) -> VericodeResult<OtpRecord> {
        otp_records::get_otp_record(&self.pool, id).await
    }

    pub async fn delete_otp_record(&self, id: &str) -> VericodeResult<()> {
        otp_records::delete_otp_record(&self.pool, id).await
    }

    pub async fn delete_expired_otp_records(&self, now: DateTime<Utc>) -> VericodeResult<u64> {
        otp_records::delete_expired_otp_records(&self.pool, now).await
    }

    pub async fn list_ai_providers(&self) -> VericodeResult<Vec<AiProvider>> {
        ai_providers::list_ai_providers(&self.pool, self.secrets.as_ref()).await
    }

    pub async fn get_ai_provider(&self, id: &str) -> VericodeResult<AiProvider> {
        ai_providers::get_ai_provider(&self.pool, self.secrets.as_ref(), id).await
    }

    pub async fn get_active_auto_learn_provider(&self) -> VericodeResult<Option<AiProvider>> {
        ai_providers::get_active_auto_learn_provider(&self.pool, self.secrets.as_ref()).await
    }

    pub async fn create_ai_provider(
        &self,
        input: CreateAiProviderInput,
    ) -> VericodeResult<AiProvider> {
        ai_providers::create_ai_provider(&self.pool, self.secrets.as_ref(), input).await
    }

    pub async fn update_ai_provider(
        &self,
        input: UpdateAiProviderInput,
    ) -> VericodeResult<AiProvider> {
        ai_providers::update_ai_provider(&self.pool, self.secrets.as_ref(), input).await
    }

    pub async fn delete_ai_provider(&self, id: &str) -> VericodeResult<()> {
        ai_providers::delete_ai_provider(&self.pool, self.secrets.as_ref(), id).await
    }

    pub async fn read_ai_api_key(&self, id: &str) -> VericodeResult<Option<Redacted<String>>> {
        ai_providers::read_ai_api_key(&self.pool, self.secrets.as_ref(), id).await
    }

    pub async fn list_parsing_rules(&self) -> VericodeResult<Vec<ParsingRuleSummary>> {
        parsing_rules::list_parsing_rules(&self.pool).await
    }

    pub async fn get_parsing_rule(&self, id: &str) -> VericodeResult<ParsingRuleSummary> {
        parsing_rules::get_parsing_rule(&self.pool, id).await
    }

    pub async fn list_enabled_local_rules(&self) -> VericodeResult<Vec<LocalParsingRule>> {
        parsing_rules::list_enabled_local_rules(&self.pool).await
    }

    pub async fn save_parsing_rule(
        &self,
        input: SaveParsingRuleInput,
    ) -> VericodeResult<ParsingRuleSummary> {
        parsing_rules::save_parsing_rule(&self.pool, input).await
    }

    pub async fn set_parsing_rule_status(
        &self,
        id: &str,
        status: RuleStatus,
    ) -> VericodeResult<ParsingRuleSummary> {
        parsing_rules::set_parsing_rule_status(&self.pool, id, status).await
    }

    pub async fn rollback_parsing_rule(
        &self,
        rule_id: &str,
        target_version: u32,
    ) -> VericodeResult<ParsingRuleSummary> {
        parsing_rules::rollback_parsing_rule(&self.pool, rule_id, target_version).await
    }

    pub async fn delete_parsing_rule(&self, id: &str) -> VericodeResult<()> {
        parsing_rules::delete_parsing_rule(&self.pool, id).await
    }

    pub async fn list_rule_versions(&self, rule_id: &str) -> VericodeResult<Vec<ParsingRuleVersion>> {
        parsing_rules::list_rule_versions(&self.pool, rule_id).await
    }

    pub async fn record_rule_hit(&self, rule_id: &str) -> VericodeResult<()> {
        parsing_rules::record_rule_hit(&self.pool, rule_id).await
    }

    pub async fn record_rule_fail(&self, rule_id: &str) -> VericodeResult<()> {
        parsing_rules::record_rule_fail(&self.pool, rule_id).await
    }

    pub async fn record_rule_test(
        &self,
        rule_id: &str,
        rule_version: u32,
        passed: bool,
        extracted_summary: Option<&str>,
        failure_reason: Option<&str>,
    ) -> VericodeResult<()> {
        parsing_rules::record_rule_test(
            &self.pool,
            rule_id,
            rule_version,
            passed,
            extracted_summary,
            failure_reason,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_ai_learning_log(
        &self,
        provider_id: Option<&str>,
        rule_id: Option<&str>,
        rule_version: Option<u32>,
        sender_summary: &str,
        status: &str,
        error_code: Option<&str>,
        latency_ms: Option<i64>,
    ) -> VericodeResult<()> {
        parsing_rules::record_ai_learning_log(
            &self.pool,
            provider_id,
            rule_id,
            rule_version,
            sender_summary,
            status,
            error_code,
            latency_ms,
        )
        .await
    }

    pub async fn list_ai_learning_logs(
        &self,
        limit: i64,
    ) -> VericodeResult<Vec<AiLearningLogEntry>> {
        parsing_rules::list_ai_learning_logs(&self.pool, limit).await
    }

    pub async fn get_ai_learning_stats(&self) -> VericodeResult<AiLearningStats> {
        parsing_rules::get_ai_learning_stats(&self.pool).await
    }

    pub async fn list_devices(&self) -> VericodeResult<Vec<PairedDevice>> {
        devices::list_devices(&self.pool).await
    }

    pub async fn create_paired_device(
        &self,
        name: &str,
        platform: &str,
        last_ip: Option<&str>,
        token_hash: &str,
    ) -> VericodeResult<PairedDevice> {
        devices::create_paired_device(&self.pool, name, platform, last_ip, token_hash).await
    }

    pub async fn authenticate_device(
        &self,
        device_id: &str,
        token_hash: &str,
        peer_ip: Option<&str>,
    ) -> VericodeResult<Option<PairedDevice>> {
        devices::authenticate_device(&self.pool, device_id, token_hash, peer_ip).await
    }

    pub async fn set_device_allow_receive(
        &self,
        device_id: &str,
        allow_receive: bool,
    ) -> VericodeResult<PairedDevice> {
        devices::set_device_allow_receive(&self.pool, device_id, allow_receive).await
    }

    pub async fn revoke_and_delete_device(&self, device_id: &str) -> VericodeResult<()> {
        devices::revoke_and_delete_device(&self.pool, device_id).await
    }

    pub async fn record_message_delivery(
        &self,
        message_id: &str,
        device_id: Option<&str>,
        message_type: &str,
        expires_at: DateTime<Utc>,
    ) -> VericodeResult<bool> {
        devices::record_message_delivery(&self.pool, message_id, device_id, message_type, expires_at)
            .await
    }

    pub async fn cleanup_expired_delivery_logs(&self, now: DateTime<Utc>) -> VericodeResult<u64> {
        devices::cleanup_expired_delivery_logs(&self.pool, now).await
    }

    // --- Google Authenticator / TOTP Account Management ---

    pub async fn list_totp_accounts(&self) -> VericodeResult<Vec<TotpAccount>> {
        totp_accounts::list_totp_accounts(&self.pool, self.secrets.as_ref()).await
    }

    pub async fn get_totp_account(&self, id: &str) -> VericodeResult<TotpAccount> {
        totp_accounts::get_totp_account(&self.pool, self.secrets.as_ref(), id).await
    }

    pub async fn create_totp_account(
        &self,
        input: CreateTotpAccountInput,
    ) -> VericodeResult<TotpAccount> {
        totp_accounts::create_totp_account(&self.pool, self.secrets.as_ref(), input).await
    }

    pub async fn update_totp_account(
        &self,
        input: UpdateTotpAccountInput,
    ) -> VericodeResult<TotpAccount> {
        totp_accounts::update_totp_account(&self.pool, self.secrets.as_ref(), input).await
    }

    pub async fn delete_totp_account(&self, id: &str) -> VericodeResult<()> {
        totp_accounts::delete_totp_account(&self.pool, self.secrets.as_ref(), id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use vericode_core::{EmailSecurityMode, EmailSyncStatus, LogLevel, NetworkBindMode};

    #[tokio::test]
    async fn migrations_create_all_twelve_initial_tables() {
        let dir = tempdir().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let storage = StorageService::connect_with_secret_store(dir.path(), secrets)
            .await
            .expect("connect storage");

        let tables: Vec<(String,)> = sqlx::query_as(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx_%'",
        )
        .fetch_all(storage.pool())
        .await
        .expect("list tables");

        let names: Vec<String> = tables.into_iter().map(|(name,)| name).collect();
        for expected in [
            "app_settings",
            "email_accounts",
            "email_cursors",
            "otp_records",
            "ai_providers",
            "ai_learning_logs",
            "parsing_rules",
            "parsing_rule_versions",
            "parsing_rule_tests",
            "devices",
            "device_tokens",
            "message_delivery_logs",
        ] {
            assert!(
                names.contains(&expected.to_string()),
                "missing table {expected}; found {names:?}"
            );
        }
    }

    #[tokio::test]
    async fn email_account_crud_persists_across_restart_without_plaintext_password_in_sqlite() {
        let dir = tempdir().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let raw_password = "app-secret-password-99887766";

        let storage = StorageService::connect_with_secret_store(dir.path(), secrets.clone())
            .await
            .expect("initial connect");

        let created = storage
            .create_email_account(CreateEmailAccountInput {
                name: "Company Mail".to_string(),
                email_address: "Alice@Example.com".to_string(),
                imap_host: "imap.example.com".to_string(),
                imap_port: 993,
                security_mode: EmailSecurityMode::Tls,
                proxy_mode: vericode_core::EmailProxyMode::None,
                proxy_host: None,
                proxy_port: None,
                username: "alice@example.com".to_string(),
                password: raw_password.to_string(),
                enabled: true,
            })
            .await
            .expect("create account");

        assert_eq!(created.email_address, "alice@example.com");
        assert!(created.has_password);
        assert_eq!(created.listen_status, EmailSyncStatus::Idle);

        // Duplicate email must fail with CONFLICT.
        let dup_err = storage
            .create_email_account(CreateEmailAccountInput {
                name: "Duplicate".to_string(),
                email_address: "alice@example.com".to_string(),
                imap_host: "imap.example.com".to_string(),
                imap_port: 993,
                security_mode: EmailSecurityMode::Tls,
                proxy_mode: vericode_core::EmailProxyMode::None,
                proxy_host: None,
                proxy_port: None,
                username: "alice@example.com".to_string(),
                password: "other-password".to_string(),
                enabled: true,
            })
            .await
            .expect_err("duplicate should fail");
        assert_eq!(dup_err.code(), "CONFLICT");

        // Update metadata without passing a new password: old password must stay intact,
        // and per-mailbox proxy config persists cleanly.
        let updated = storage
            .update_email_account(UpdateEmailAccountInput {
                id: created.id.clone(),
                name: "Primary Work Mail".to_string(),
                email_address: "alice@example.com".to_string(),
                imap_host: "imap.corp.example.com".to_string(),
                imap_port: 993,
                security_mode: EmailSecurityMode::StartTls,
                proxy_mode: vericode_core::EmailProxyMode::Socks5,
                proxy_host: Some("127.0.0.1".to_string()),
                proxy_port: Some(7890),
                username: "alice".to_string(),
                password: None,
                enabled: false,
            })
            .await
            .expect("update account");
        assert_eq!(updated.name, "Primary Work Mail");
        assert_eq!(updated.proxy_mode, vericode_core::EmailProxyMode::Socks5);
        assert_eq!(updated.proxy_host.as_deref(), Some("127.0.0.1"));
        assert_eq!(updated.proxy_port, Some(7890));
        assert!(!updated.enabled);
        assert_eq!(updated.listen_status, EmailSyncStatus::Disabled);
        assert_eq!(
            storage
                .read_email_password(&created.id)
                .await
                .expect("read password")
                .expose(),
            raw_password
        );

        let db_path = storage.db_path().to_path_buf();
        storage.close().await;

        // Verify raw SQLite database file NEVER contains the plaintext password.
        let raw_db_bytes = std::fs::read(&db_path).expect("read sqlite file");
        assert!(
            !raw_db_bytes
                .windows(raw_password.len())
                .any(|window| window == raw_password.as_bytes()),
            "plaintext password leaked into SQLite database file!"
        );

        // Simulate app restart against the same data directory and secret store.
        let reopened = StorageService::connect_with_secret_store(dir.path(), secrets.clone())
            .await
            .expect("reopen storage");
        let accounts = reopened.list_email_accounts().await.expect("list accounts");
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].name, "Primary Work Mail");
        assert!(accounts[0].has_password);

        // Toggle re-enable and then delete (verifying secret cleanup).
        let reenabled = reopened
            .set_email_account_enabled(&created.id, true)
            .await
            .expect("re-enable");
        assert!(reenabled.enabled);
        assert_eq!(reenabled.listen_status, EmailSyncStatus::Idle);

        reopened
            .delete_email_account(&created.id)
            .await
            .expect("delete account");
        assert!(reopened.list_email_accounts().await.unwrap().is_empty());
        assert!(secrets
            .get_secret(&format!("email:{}", created.id))
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn app_settings_validate_and_persist_across_restart() {
        let dir = tempdir().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let storage = StorageService::connect_with_secret_store(dir.path(), secrets.clone())
            .await
            .expect("connect");

        let defaults = storage.get_app_settings().await.expect("defaults");
        assert_eq!(defaults.lan_port, 18765);
        assert_eq!(defaults.otp_retention_minutes, 10);
        assert!(defaults.notifications_enabled);
        assert!(defaults.popup_enabled);
        assert!(defaults.sound_enabled);

        let invalid = storage
            .update_app_settings(UpdateAppSettingsInput {
                auto_launch: false,
                notifications_enabled: true,
                popup_enabled: true,
                sound_enabled: true,
                notch_hud_enabled: true,
                otp_retention_minutes: 10,
                lan_port: 80,
                network_bind_mode: NetworkBindMode::Auto,
                network_bind_value: None,
                log_level: LogLevel::Info,
            })
            .await
            .expect_err("privileged port must be rejected");
        assert_eq!(invalid.code(), "INVALID_INPUT");

        let saved = storage
            .update_app_settings(UpdateAppSettingsInput {
                auto_launch: true,
                notifications_enabled: false,
                popup_enabled: false,
                sound_enabled: false,
                notch_hud_enabled: false,
                otp_retention_minutes: 15,
                lan_port: 19876,
                network_bind_mode: NetworkBindMode::ManualIp,
                network_bind_value: Some("192.168.10.25".to_string()),
                log_level: LogLevel::Warn,
            })
            .await
            .expect("save settings");
        assert!(!saved.notch_hud_enabled);
        assert_eq!(saved.lan_port, 19876);
        assert_eq!(saved.network_bind_value.as_deref(), Some("192.168.10.25"));

        storage.close().await;

        let reopened = StorageService::connect_with_secret_store(dir.path(), secrets)
            .await
            .expect("reopen");
        let reloaded = reopened.get_app_settings().await.expect("reloaded");
        assert!(reloaded.auto_launch);
        assert!(!reloaded.notifications_enabled);
        assert_eq!(reloaded.otp_retention_minutes, 15);
        assert_eq!(reloaded.lan_port, 19876);
        assert_eq!(reloaded.network_bind_mode, NetworkBindMode::ManualIp);
        assert_eq!(reloaded.network_bind_value.as_deref(), Some("192.168.10.25"));
        assert_eq!(reloaded.log_level, LogLevel::Warn);
    }

    #[tokio::test]
    async fn email_cursors_and_otp_records_support_dedup_and_expiry_cleanup() {
        let dir = tempdir().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let storage = StorageService::connect_with_secret_store(dir.path(), secrets)
            .await
            .expect("connect");

        let account = storage
            .create_email_account(CreateEmailAccountInput {
                name: "Listener Mail".to_string(),
                email_address: "listener@example.com".to_string(),
                imap_host: "imap.example.com".to_string(),
                imap_port: 993,
                security_mode: EmailSecurityMode::Tls,
                proxy_mode: vericode_core::EmailProxyMode::None,
                proxy_host: None,
                proxy_port: None,
                username: "listener@example.com".to_string(),
                password: "imap-secret-password".to_string(),
                enabled: true,
            })
            .await
            .expect("create account");

        assert!(storage
            .get_email_cursor(&account.id, "INBOX")
            .await
            .unwrap()
            .is_none());

        storage
            .upsert_email_cursor(&account.id, "INBOX", Some(12345), 100)
            .await
            .expect("insert cursor");
        storage
            .upsert_email_cursor(&account.id, "INBOX", Some(12345), 105)
            .await
            .expect("advance cursor");

        let cursor = storage
            .get_email_cursor(&account.id, "INBOX")
            .await
            .unwrap()
            .expect("cursor exists");
        assert_eq!(cursor.uidvalidity, Some(12345));
        assert_eq!(cursor.last_uid, 105);

        let now = Utc::now();
        let active = storage
            .insert_otp_record(CreateOtpRecordInput {
                code: "654321".to_string(),
                source_type: vericode_core::OtpSourceType::Email,
                source_name: "Listener Mail".to_string(),
                sender: "security@example.com".to_string(),
                subject: Some("Login Code".to_string()),
                received_at: now,
                expires_at: now + chrono::Duration::minutes(10),
                email_account_id: Some(account.id.clone()),
                rule_id: None,
            })
            .await
            .expect("insert active otp");

        storage
            .insert_otp_record(CreateOtpRecordInput {
                code: "111111".to_string(),
                source_type: vericode_core::OtpSourceType::Email,
                source_name: "Listener Mail".to_string(),
                sender: "security@example.com".to_string(),
                subject: Some("Expired Code".to_string()),
                received_at: now - chrono::Duration::minutes(20),
                expires_at: now - chrono::Duration::minutes(5),
                email_account_id: Some(account.id.clone()),
                rule_id: None,
            })
            .await
            .expect("insert expired otp");

        let listed = storage.list_active_otp_records(20).await.expect("list active");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, active.id);
        assert!(!listed[0].copied);

        storage.mark_otp_copied(&active.id).await.expect("mark copied");
        let after_copy = storage.list_active_otp_records(20).await.expect("list");
        assert!(after_copy[0].copied);

        let deleted = storage
            .delete_expired_otp_records(now)
            .await
            .expect("delete expired");
        assert_eq!(deleted, 1);
    }

    #[tokio::test]
    async fn ai_provider_secrets_and_versioned_rule_rollback_and_stats_work() {
        let dir = tempdir().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let storage = StorageService::connect_with_secret_store(dir.path(), secrets.clone())
            .await
            .expect("connect");

        let api_key_plain = "sk-vericode-secret-api-key-99999";
        let provider = storage
            .create_ai_provider(CreateAiProviderInput {
                name: "OpenAI Compat".to_string(),
                kind: vericode_core::AiProviderKind::OpenAiCompatible,
                base_url: "https://api.openai.com/v1".to_string(),
                api_key: Some(api_key_plain.to_string()),
                model: "gpt-4o-mini".to_string(),
                timeout_secs: 30,
                max_retries: 2,
                enabled: true,
                auto_learn: true,
                auto_enable_rule: true,
            })
            .await
            .expect("create ai provider");
        assert!(provider.has_api_key);

        let v1 = storage
            .save_parsing_rule(SaveParsingRuleInput {
                id: None,
                rule_name: "acme_otp".to_string(),
                source_label: "security@acme.com".to_string(),
                status: RuleStatus::Enabled,
                match_cond: vericode_core::RuleMatchCondition {
                    sender_pattern: Some(r"security@acme\.com".to_string()),
                    subject_pattern: Some("验证码".to_string()),
                    body_anchors: vec!["本次验证码为".to_string()],
                },
                extract: vericode_core::RuleExtractConfig {
                    pattern: r"验证码为[:：]?\s*(\d{6})".to_string(),
                    capture_group: 1,
                    code_type: vericode_core::CodeType::Numeric,
                    code_length: Some(6),
                },
                expires_minutes: Some(5),
                confidence: 0.96,
                created_source: "ai".to_string(),
            })
            .await
            .expect("save v1");
        assert_eq!(v1.current_version, 1);

        // Saving an unreviewed AI draft for an already-enabled rule must append v2 without overriding active v1.
        let after_draft = storage
            .save_parsing_rule(SaveParsingRuleInput {
                id: None,
                rule_name: "acme_otp".to_string(),
                source_label: "security@acme.com".to_string(),
                status: RuleStatus::PendingReview,
                match_cond: v1.match_cond.clone(),
                extract: vericode_core::RuleExtractConfig {
                    pattern: r"动态码[:：]?\s*(\d{6})".to_string(),
                    capture_group: 1,
                    code_type: vericode_core::CodeType::Numeric,
                    code_length: Some(6),
                },
                expires_minutes: Some(10),
                confidence: 0.65,
                created_source: "ai".to_string(),
            })
            .await
            .expect("save v2 draft");
        assert_eq!(after_draft.current_version, 1);
        assert_eq!(after_draft.status, RuleStatus::Enabled);

        let versions = storage.list_rule_versions(&v1.id).await.expect("versions");
        assert_eq!(versions.len(), 2);

        // Explicitly switch to v2, then rollback to v1.
        let rolled_to_v2 = storage
            .rollback_parsing_rule(&v1.id, 2)
            .await
            .expect("switch to v2");
        assert_eq!(rolled_to_v2.current_version, 2);
        let rolled_back_v1 = storage
            .rollback_parsing_rule(&v1.id, 1)
            .await
            .expect("rollback v1");
        assert_eq!(rolled_back_v1.current_version, 1);

        // Stats & hit rate calculation.
        storage.record_rule_hit(&v1.id).await.unwrap();
        storage.record_rule_hit(&v1.id).await.unwrap();
        storage.record_rule_hit(&v1.id).await.unwrap();
        storage
            .record_ai_learning_log(
                Some(&provider.id),
                Some(&v1.id),
                Some(1),
                "security@acme.com",
                "auto_enabled",
                None,
                Some(850),
            )
            .await
            .unwrap();

        let stats = storage.get_ai_learning_stats().await.expect("stats");
        assert_eq!(stats.local_rule_hits, 3);
        assert_eq!(stats.total_ai_calls, 1);
        assert_eq!(stats.rules_generated_success, 1);
        assert!((stats.local_hit_rate - 0.75).abs() < 0.001);

        let db_path = storage.db_path().to_path_buf();
        storage.close().await;

        let raw_db_bytes = std::fs::read(&db_path).expect("read sqlite file");
        assert!(
            !raw_db_bytes
                .windows(api_key_plain.len())
                .any(|w| w == api_key_plain.as_bytes()),
            "AI API key leaked into SQLite database!"
        );
    }

    #[tokio::test]
    async fn paired_device_auth_revocation_and_message_dedup_work() {
        let dir = tempdir().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let storage = StorageService::connect_with_secret_store(dir.path(), secrets)
            .await
            .expect("connect");

        let token_hash = "deadbeefcafebabe0123456789abcdef0123456789abcdef0123456789abcdef";
        let device = storage
            .create_paired_device("Pixel 9", "android", Some("192.168.1.44"), token_hash)
            .await
            .expect("create paired device");
        assert!(device.allow_receive);
        assert!(device.online);

        // Authorized token succeeds; wrong token fails.
        assert!(storage
            .authenticate_device(&device.id, token_hash, Some("192.168.1.45"))
            .await
            .unwrap()
            .is_some());
        assert!(storage
            .authenticate_device(&device.id, "wrong-hash", None)
            .await
            .unwrap()
            .is_none());

        // Message deduplication.
        let exp = Utc::now() + chrono::Duration::minutes(10);
        assert!(storage
            .record_message_delivery("msg-unique-1", Some(&device.id), "otp.received", exp)
            .await
            .unwrap());
        assert!(!storage
            .record_message_delivery("msg-unique-1", Some(&device.id), "otp.received", exp)
            .await
            .unwrap());

        // Toggle allow_receive off, then revoke device completely.
        let muted = storage
            .set_device_allow_receive(&device.id, false)
            .await
            .expect("mute");
        assert!(!muted.allow_receive);

        storage
            .revoke_and_delete_device(&device.id)
            .await
            .expect("revoke");
        assert!(storage
            .authenticate_device(&device.id, token_hash, None)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn zero_plaintext_secrets_leak_into_sqlite_file_bytes() {
        let dir = tempdir().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let storage = StorageService::connect_with_secret_store(dir.path(), secrets)
            .await
            .expect("connect");

        let mail_secret = "SUPER_SECRET_IMAP_PASS_998877";
        let ai_secret = "sk-SUPER_SECRET_AI_KEY_554433";
        let raw_device_token = "RAW_DEVICE_TOKEN_NEVER_IN_SQLITE_112233";
        let totp_secret = "JBSWY3DPEHPK3PXP";

        storage
            .create_email_account(CreateEmailAccountInput {
                name: "Audit Mail".to_string(),
                email_address: "audit@example.com".to_string(),
                imap_host: "imap.example.com".to_string(),
                imap_port: 993,
                security_mode: EmailSecurityMode::Tls,
                proxy_mode: vericode_core::EmailProxyMode::None,
                proxy_host: None,
                proxy_port: None,
                username: "audit@example.com".to_string(),
                password: mail_secret.to_string(),
                enabled: false,
            })
            .await
            .expect("create mailbox");

        storage
            .create_ai_provider(CreateAiProviderInput {
                name: "Audit AI".to_string(),
                kind: vericode_core::AiProviderKind::OpenAiCompatible,
                base_url: "https://api.example.com/v1".to_string(),
                api_key: Some(ai_secret.to_string()),
                model: "gpt-4o-mini".to_string(),
                timeout_secs: 15,
                max_retries: 1,
                enabled: false,
                auto_learn: false,
                auto_enable_rule: false,
            })
            .await
            .expect("create provider");

        // Store only the hash of the raw device token, mirroring DeviceManager behavior.
        let token_hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        storage
            .create_paired_device("Audit Phone", "android", Some("192.168.1.20"), token_hash)
            .await
            .expect("create device");

        let created_totp = storage
            .create_totp_account(CreateTotpAccountInput {
                name: "Google Account".to_string(),
                issuer: "Google".to_string(),
                account_name: "audit@gmail.com".to_string(),
                secret: "jbsw y3dp ehpk 3pxp".to_string(),
                digits: 6,
                period_secs: 30,
                algorithm: vericode_core::TotpAlgorithm::Sha1,
            })
            .await
            .expect("create totp");
        assert!(created_totp.has_secret);
        assert_eq!(created_totp.current_code.as_deref().map(str::len), Some(6));

        drop(storage);

        // Scan the SQLite database file and WAL/SHM sidecars for any plaintext secret leakage.
        for file_name in ["vericode.db", "vericode.db-wal", "vericode.db-shm"] {
            let path = dir.path().join(file_name);
            if path.exists() {
                let bytes = std::fs::read(&path).expect("read sqlite artifact");
                let lossy = String::from_utf8_lossy(&bytes);
                assert!(
                    !lossy.contains(mail_secret),
                    "plaintext mailbox password leaked into {file_name}"
                );
                assert!(
                    !lossy.contains(ai_secret),
                    "plaintext AI API key leaked into {file_name}"
                );
                assert!(
                    !lossy.contains(raw_device_token),
                    "raw device token leaked into {file_name}"
                );
                assert!(
                    !lossy.contains(totp_secret),
                    "plaintext TOTP secret leaked into {file_name}"
                );
            }
        }
    }
}

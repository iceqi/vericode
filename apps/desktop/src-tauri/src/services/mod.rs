use crate::ai::AiRuntime;
use crate::commands::{validate_ping_message, PingRequest, PingResponse};
use crate::device::DeviceRuntime;
use crate::email::EmailRuntime;
use crate::network::NetworkRuntime;
use crate::notification::{
    play_notification_sound, primary_display_has_notch, NotificationRuntime,
};
use crate::rules::RuleRuntime;
use crate::storage::StorageRuntime;
use chrono::Utc;
use std::time::Duration;
use vericode_core::{
    AiConnectionTestInput, AiConnectionTestResult, AiLearningLogEntry, AiLearningStats, AiProvider,
    AppBootstrapInfo, AppSettings, CreateAiProviderInput, CreateEmailAccountInput,
    CreateTotpAccountInput, EmailAccount, EmailConnectionTestInput, EmailConnectionTestResult,
    LanServerStatus, LearnRuleFromSampleInput, LearnRuleOutcome, LocalParsingRule,
    NetworkInterfaceInfo, NormalizedEmail, OtpRecord, PairedDevice, PairingSessionInfo,
    ParsingRuleSummary, ParsingRuleVersion, RuleStatus, RuleVerificationReport,
    SaveParsingRuleInput, TestParsingRuleInput, TotpAccount, UpdateAiProviderInput,
    UpdateAppSettingsInput, UpdateEmailAccountInput, UpdateTotpAccountInput, VericodeError,
    VericodeResult, DEFAULT_LAN_PORT, DEFAULT_OTP_TTL_MINUTES,
};
use vericode_rule_engine::verify_rule_against_email;
use vericode_storage::StorageService;

/// Shared desktop host state owned by Tauri and orchestrated independently of frontend views.
#[derive(Debug)]
pub struct AppState {
    storage: StorageRuntime,
    email: EmailRuntime,
    rules: RuleRuntime,
    ai: AiRuntime,
    network: NetworkRuntime,
    device: DeviceRuntime,
    notification: NotificationRuntime,
    auto_listen: bool,
}

impl AppState {
    pub fn from_storage(storage: StorageService) -> Self {
        Self::new_inner(storage, true)
    }

    #[cfg(test)]
    pub fn for_testing(storage: StorageService) -> Self {
        Self::new_inner(storage, false)
    }

    fn new_inner(storage: StorageService, auto_listen: bool) -> Self {
        Self {
            storage: StorageRuntime::from_service(storage),
            email: EmailRuntime::new(),
            rules: RuleRuntime::new(),
            ai: AiRuntime::new(),
            network: NetworkRuntime::new(DEFAULT_LAN_PORT),
            device: DeviceRuntime::new(),
            notification: NotificationRuntime::new(),
            auto_listen,
        }
    }

    /// Attaches the Tauri AppHandle to notification / tray / Notch HUD controllers.
    pub fn attach_app_handle(&self, app_handle: tauri::AppHandle) {
        self.notification.attach(app_handle);
    }

    /// Starts background mailbox listeners, LAN TLS/WS server, local rules hydration, and OTP cleanup.
    pub fn start_background_services(&self) {
        let storage = self.storage.service();
        let rules = self.rules.clone();
        let ai = self.ai.clone();
        let email = self.email.clone();
        let notification = self.notification.clone();
        let network = self.network.clone();
        let device = self.device.clone();

        tauri::async_runtime::spawn(async move {
            // Startup cleanup of expired OTPs & delivery logs, plus rule/AI/device counts.
            if let Ok(deleted) = storage.delete_expired_otp_records(Utc::now()).await {
                notification.handle_expired_cleanup(deleted);
            }
            let _ = storage.cleanup_expired_delivery_logs(Utc::now()).await;
            rules.reload_from_storage(&storage).await;
            ai.refresh_provider_count(&storage).await;
            device.refresh_paired_count(&storage).await;

            if let Err(err) = network
                .start_or_restart(
                    storage.clone(),
                    device.clone(),
                    rules.clone(),
                    ai.clone(),
                    notification.clone(),
                )
                .await
            {
                tracing::warn!(error = %err, "Failed to start LAN server on boot");
            }

            if let Err(err) = email
                .start_enabled_accounts(storage.clone(), rules, ai, notification.clone())
                .await
            {
                tracing::warn!(error = %err, "Failed to start enabled email listeners");
            }

            // Periodic cleanup of expired OTPs and message delivery logs every 15 seconds.
            let mut interval = tokio::time::interval(Duration::from_secs(15));
            loop {
                interval.tick().await;
                let now = Utc::now();
                if let Ok(deleted) = storage.delete_expired_otp_records(now).await {
                    notification.handle_expired_cleanup(deleted);
                }
                let _ = storage.cleanup_expired_delivery_logs(now).await;
            }
        });
    }

    pub fn bootstrap_info(&self) -> AppBootstrapInfo {
        AppBootstrapInfo {
            app_name: "Vericode".to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            platform: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            has_notch: primary_display_has_notch(),
            lan_default_port: self.network.port(),
            otp_default_ttl_minutes: DEFAULT_OTP_TTL_MINUTES,
            server_time_utc: Utc::now(),
            modules: vec![
                self.storage.health(),
                self.email.health(),
                self.rules.health(),
                self.ai.health(),
                self.network.health(),
                self.device.health(),
                self.notification.health(),
            ],
        }
    }

    pub fn handle_ping(&self, request: PingRequest) -> VericodeResult<PingResponse> {
        let echo = validate_ping_message(&request.message)?;
        Ok(PingResponse {
            echo,
            server_time_utc: Utc::now(),
        })
    }

    pub async fn get_app_settings(&self) -> VericodeResult<AppSettings> {
        self.storage.get_app_settings().await
    }

    pub async fn update_app_settings(
        &self,
        input: UpdateAppSettingsInput,
    ) -> VericodeResult<AppSettings> {
        let prev = self.storage.get_app_settings().await?;
        let saved = self.storage.update_app_settings(input).await?;
        let network_changed = prev.lan_port != saved.lan_port
            || prev.network_bind_mode != saved.network_bind_mode
            || prev.network_bind_value != saved.network_bind_value;
        if self.auto_listen && network_changed {
            let _ = self
                .network
                .start_or_restart(
                    self.storage.service(),
                    self.device.clone(),
                    self.rules.clone(),
                    self.ai.clone(),
                    self.notification.clone(),
                )
                .await;
        }
        Ok(saved)
    }

    pub async fn list_email_accounts(&self) -> VericodeResult<Vec<EmailAccount>> {
        self.storage.list_email_accounts().await
    }

    pub async fn create_email_account(
        &self,
        input: CreateEmailAccountInput,
    ) -> VericodeResult<EmailAccount> {
        let created = self.storage.create_email_account(input).await?;
        if self.auto_listen {
            self.email.reconcile_account(
                created.clone(),
                self.storage.service(),
                self.rules.clone(),
                self.ai.clone(),
                self.notification.clone(),
            );
        }
        Ok(created)
    }

    pub async fn update_email_account(
        &self,
        input: UpdateEmailAccountInput,
    ) -> VericodeResult<EmailAccount> {
        let updated = self.storage.update_email_account(input).await?;
        if self.auto_listen {
            self.email.reconcile_account(
                updated.clone(),
                self.storage.service(),
                self.rules.clone(),
                self.ai.clone(),
                self.notification.clone(),
            );
        }
        Ok(updated)
    }

    pub async fn set_email_account_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> VericodeResult<EmailAccount> {
        let updated = self.storage.set_email_account_enabled(id, enabled).await?;
        if self.auto_listen {
            self.email.reconcile_account(
                updated.clone(),
                self.storage.service(),
                self.rules.clone(),
                self.ai.clone(),
                self.notification.clone(),
            );
        }
        Ok(updated)
    }

    pub async fn delete_email_account(&self, id: &str) -> VericodeResult<()> {
        if self.auto_listen {
            self.email.stop_account(id);
        }
        self.storage.delete_email_account(id).await
    }

    pub async fn test_email_connection(
        &self,
        input: EmailConnectionTestInput,
    ) -> VericodeResult<EmailConnectionTestResult> {
        self.email
            .test_connection(&self.storage.service(), input)
            .await
    }

    pub fn sync_email_account_now(&self, id: &str) -> VericodeResult<()> {
        self.email.trigger_sync_now(id)
    }

    pub async fn list_active_otp_records(&self, limit: Option<i64>) -> VericodeResult<Vec<OtpRecord>> {
        let _ = self.storage.delete_expired_otp_records(Utc::now()).await;
        self.storage
            .list_active_otp_records(limit.unwrap_or(50))
            .await
    }

    pub async fn mark_otp_copied(&self, id: &str) -> VericodeResult<()> {
        if id != "preview" {
            self.storage.mark_otp_copied(id).await?;
            self.notification.emit_otp_updated();
        }
        Ok(())
    }

    pub async fn get_otp_code_for_copy(&self, id: &str) -> VericodeResult<String> {
        if id == "preview" {
            return Ok(self
                .notification
                .current_popup_otp()
                .or_else(|| self.notification.current_notch_otp())
                .map(|o| o.code)
                .unwrap_or_else(|| "583921".to_string()));
        }
        let record = self.storage.service().get_otp_record(id).await?;
        self.storage.mark_otp_copied(id).await?;
        self.notification.emit_otp_updated();
        Ok(record.code)
    }

    pub async fn delete_otp_record(&self, id: &str) -> VericodeResult<()> {
        self.storage.service().delete_otp_record(id).await?;
        self.notification.hide_overlays_if_matches(id);
        self.notification.emit_otp_updated();
        Ok(())
    }

    pub async fn cleanup_expired_otps(&self) -> VericodeResult<u64> {
        let deleted = self.storage.delete_expired_otp_records(Utc::now()).await?;
        self.notification.handle_expired_cleanup(deleted);
        Ok(deleted)
    }

    pub fn current_notch_otp(&self) -> Option<OtpRecord> {
        self.notification.current_notch_otp()
    }

    pub fn hide_notch_hud(&self) {
        self.notification.hide_notch_hud();
    }

    pub fn current_popup_otp(&self) -> Option<OtpRecord> {
        self.notification.current_popup_otp()
    }

    pub fn hide_otp_popup(&self) {
        self.notification.hide_otp_popup();
    }

    pub fn play_notification_sound(&self) {
        play_notification_sound();
    }

    pub fn open_main_window(&self) {
        self.notification.show_main_window();
    }

    async fn build_preview_otp(&self, subject: &str) -> VericodeResult<OtpRecord> {
        let active = self.storage.list_active_otp_records(1).await?;
        if let Some(latest) = active.into_iter().next() {
            return Ok(latest);
        }
        let now = Utc::now();
        Ok(OtpRecord {
            id: "preview".to_string(),
            code: "583921".to_string(),
            source_type: vericode_core::OtpSourceType::Email,
            source_name: "demo@vericode.local".to_string(),
            sender: "Vericode Security".to_string(),
            subject: Some(subject.to_string()),
            received_at: now,
            expires_at: now + chrono::Duration::seconds(60),
            copied: false,
            email_account_id: None,
            rule_id: None,
        })
    }

    /// Shows the latest active OTP in the macOS Notch HUD only if the primary display has a notch.
    pub async fn preview_notch_hud(&self) -> VericodeResult<OtpRecord> {
        if !primary_display_has_notch() {
            return Err(VericodeError::InvalidInput(
                "当前主屏幕未检测到硬件刘海，已跳过刘海显示".to_string(),
            ));
        }
        let otp = self.build_preview_otp("刘海验证码胶囊预览").await?;
        self.notification.show_notch_hud(otp.clone());
        Ok(otp)
    }

    /// Shows the latest active OTP (or a 60s preview sample) in the desktop floating popup window.
    pub async fn preview_otp_popup(&self) -> VericodeResult<OtpRecord> {
        let otp = self.build_preview_otp("验证码提示弹窗预览").await?;
        let settings = self.storage.get_app_settings().await?;
        if settings.sound_enabled {
            play_notification_sound();
        }
        self.notification.show_otp_popup(otp.clone());
        Ok(otp)
    }

    // --- AI Providers ---

    pub async fn list_ai_providers(&self) -> VericodeResult<Vec<AiProvider>> {
        self.storage.service().list_ai_providers().await
    }

    pub async fn create_ai_provider(
        &self,
        input: CreateAiProviderInput,
    ) -> VericodeResult<AiProvider> {
        let created = self.storage.service().create_ai_provider(input).await?;
        self.ai.refresh_provider_count(&self.storage.service()).await;
        Ok(created)
    }

    pub async fn update_ai_provider(
        &self,
        input: UpdateAiProviderInput,
    ) -> VericodeResult<AiProvider> {
        let updated = self.storage.service().update_ai_provider(input).await?;
        self.ai.refresh_provider_count(&self.storage.service()).await;
        Ok(updated)
    }

    pub async fn delete_ai_provider(&self, id: &str) -> VericodeResult<()> {
        self.storage.service().delete_ai_provider(id).await?;
        self.ai.refresh_provider_count(&self.storage.service()).await;
        Ok(())
    }

    pub async fn test_ai_connection(
        &self,
        input: AiConnectionTestInput,
    ) -> VericodeResult<AiConnectionTestResult> {
        self.ai
            .test_connection(&self.storage.service(), input)
            .await
    }

    pub async fn get_ai_learning_stats(&self) -> VericodeResult<AiLearningStats> {
        self.storage.service().get_ai_learning_stats().await
    }

    pub async fn list_ai_learning_logs(
        &self,
        limit: Option<i64>,
    ) -> VericodeResult<Vec<AiLearningLogEntry>> {
        self.storage
            .service()
            .list_ai_learning_logs(limit.unwrap_or(30))
            .await
    }

    // --- Parsing Rules & Versioning ---

    pub async fn list_parsing_rules(&self) -> VericodeResult<Vec<ParsingRuleSummary>> {
        self.storage.service().list_parsing_rules().await
    }

    pub async fn save_parsing_rule(
        &self,
        input: SaveParsingRuleInput,
    ) -> VericodeResult<ParsingRuleSummary> {
        // Validate regex syntax & safety before persisting a user-edited rule.
        vericode_rule_engine::safety::validate_extract_pattern(&input.extract.pattern)?;
        if let Some(sender) = input.match_cond.sender_pattern.as_deref() {
            if !sender.trim().is_empty() {
                vericode_rule_engine::safety::compile_safe_regex(sender)?;
            }
        }
        if let Some(subject) = input.match_cond.subject_pattern.as_deref() {
            if !subject.trim().is_empty() {
                vericode_rule_engine::safety::compile_safe_regex(subject)?;
            }
        }

        let saved = self.storage.service().save_parsing_rule(input).await?;
        self.rules.reload_from_storage(&self.storage.service()).await;
        Ok(saved)
    }

    pub async fn set_parsing_rule_status(
        &self,
        id: &str,
        status: RuleStatus,
    ) -> VericodeResult<ParsingRuleSummary> {
        let updated = self
            .storage
            .service()
            .set_parsing_rule_status(id, status)
            .await?;
        self.rules.reload_from_storage(&self.storage.service()).await;
        Ok(updated)
    }

    pub async fn delete_parsing_rule(&self, id: &str) -> VericodeResult<()> {
        self.storage.service().delete_parsing_rule(id).await?;
        self.rules.reload_from_storage(&self.storage.service()).await;
        Ok(())
    }

    pub async fn list_rule_versions(
        &self,
        rule_id: &str,
    ) -> VericodeResult<Vec<ParsingRuleVersion>> {
        self.storage.service().list_rule_versions(rule_id).await
    }

    pub async fn rollback_parsing_rule(
        &self,
        rule_id: &str,
        target_version: u32,
    ) -> VericodeResult<ParsingRuleSummary> {
        let updated = self
            .storage
            .service()
            .rollback_parsing_rule(rule_id, target_version)
            .await?;
        self.rules.reload_from_storage(&self.storage.service()).await;
        Ok(updated)
    }

    pub async fn test_parsing_rule(
        &self,
        input: TestParsingRuleInput,
    ) -> VericodeResult<RuleVerificationReport> {
        let settings = self.storage.get_app_settings().await?;
        let email = NormalizedEmail {
            uid: 0,
            uidvalidity: None,
            folder: "TEST".to_string(),
            sender_name: None,
            sender_address: input.sender.trim().to_lowercase(),
            sender_display: input.sender.trim().to_string(),
            subject: input.subject.trim().to_string(),
            text_body: input.body.clone(),
            received_at: Utc::now(),
        };

        let rule = if let (Some(match_cond), Some(extract)) = (input.match_cond, input.extract) {
            LocalParsingRule {
                id: input.rule_id.clone().unwrap_or_default(),
                rule_name: input
                    .rule_name
                    .unwrap_or_else(|| "draft_rule".to_string()),
                version: 1,
                match_cond,
                extract,
                expires_minutes: input.expires_minutes,
                confidence: input.confidence.unwrap_or(0.9),
                enabled: true,
            }
        } else if let Some(rule_id) = input.rule_id.as_deref() {
            let summary = self.storage.service().get_parsing_rule(rule_id).await?;
            LocalParsingRule {
                id: summary.id,
                rule_name: summary.rule_name,
                version: summary.current_version,
                match_cond: summary.match_cond,
                extract: summary.extract,
                expires_minutes: summary.expires_minutes,
                confidence: summary.confidence,
                enabled: true,
            }
        } else {
            return Err(VericodeError::InvalidInput(
                "Provide either ruleId or draft rule match/extract fields".to_string(),
            ));
        };

        let report = verify_rule_against_email(&rule, &email, None, settings.otp_retention_minutes);

        if !rule.id.is_empty() {
            let summary_tag = if report.passed { Some("matched") } else { None };
            let reason = if report.issues.is_empty() {
                None
            } else {
                Some(report.issues.join("; "))
            };
            let _ = self
                .storage
                .service()
                .record_rule_test(
                    &rule.id,
                    rule.version,
                    report.passed,
                    summary_tag,
                    reason.as_deref(),
                )
                .await;
        }

        Ok(report)
    }

    pub async fn learn_rule_from_sample(
        &self,
        input: LearnRuleFromSampleInput,
    ) -> VericodeResult<LearnRuleOutcome> {
        let sender = input.sender.trim();
        let subject = input.subject.trim();
        let body = input.body.trim();
        if sender.is_empty() || body.is_empty() {
            return Err(VericodeError::InvalidInput(
                "Sample email sender and body must not be empty".to_string(),
            ));
        }

        let settings = self.storage.get_app_settings().await?;
        let email = NormalizedEmail {
            uid: 0,
            uidvalidity: None,
            folder: "SAMPLE".to_string(),
            sender_name: None,
            sender_address: sender.to_lowercase(),
            sender_display: sender.to_string(),
            subject: subject.to_string(),
            text_body: body.to_string(),
            received_at: Utc::now(),
        };

        let heuristic_hint = self
            .rules
            .extract_heuristic(&email, settings.otp_retention_minutes)
            .map(|h| h.code);

        match self
            .ai
            .try_learn_rule(
                &self.storage.service(),
                &self.rules,
                &email,
                heuristic_hint.as_deref(),
                settings.otp_retention_minutes,
            )
            .await?
        {
            Some(outcome) => Ok(outcome),
            None => Err(VericodeError::InvalidInput(
                "No enabled AI provider with auto-learning active".to_string(),
            )),
        }
    }

    // --- LAN Server & Paired Devices ---

    pub fn get_lan_server_status(&self) -> LanServerStatus {
        self.network.status()
    }

    pub fn list_network_interfaces(&self) -> Vec<NetworkInterfaceInfo> {
        self.network.list_interfaces()
    }

    pub async fn restart_lan_server(&self) -> VericodeResult<LanServerStatus> {
        self.network
            .start_or_restart(
                self.storage.service(),
                self.device.clone(),
                self.rules.clone(),
                self.ai.clone(),
                self.notification.clone(),
            )
            .await
    }

    pub async fn start_device_pairing(&self) -> VericodeResult<PairingSessionInfo> {
        let mut status = self.network.status();
        if !status.running {
            status = self.restart_lan_server().await?;
        }
        self.device.start_pairing_session(
            self.network.node_name(),
            status.advertised_ips,
            status.port,
            status.cert_fingerprint,
        )
    }

    pub fn cancel_device_pairing(&self) {
        self.device.cancel_pairing_session();
    }

    pub async fn list_paired_devices(&self) -> VericodeResult<Vec<PairedDevice>> {
        let list = self.storage.service().list_devices().await?;
        self.device.refresh_paired_count(&self.storage.service()).await;
        Ok(list)
    }

    pub async fn set_device_allow_receive(
        &self,
        id: &str,
        allow_receive: bool,
    ) -> VericodeResult<PairedDevice> {
        self.storage
            .service()
            .set_device_allow_receive(id, allow_receive)
            .await
    }

    pub async fn revoke_device(&self, id: &str) -> VericodeResult<()> {
        self.storage.service().revoke_and_delete_device(id).await?;
        self.device.refresh_paired_count(&self.storage.service()).await;
        Ok(())
    }

    // --- Google Authenticator / TOTP Management ---

    pub async fn list_totp_accounts(&self) -> VericodeResult<Vec<TotpAccount>> {
        self.storage.service().list_totp_accounts().await
    }

    pub async fn get_totp_account(&self, id: &str) -> VericodeResult<TotpAccount> {
        self.storage.service().get_totp_account(id).await
    }

    pub async fn create_totp_account(
        &self,
        input: CreateTotpAccountInput,
    ) -> VericodeResult<TotpAccount> {
        self.storage.service().create_totp_account(input).await
    }

    pub async fn update_totp_account(
        &self,
        input: UpdateTotpAccountInput,
    ) -> VericodeResult<TotpAccount> {
        self.storage.service().update_totp_account(input).await
    }

    pub async fn delete_totp_account(&self, id: &str) -> VericodeResult<()> {
        self.storage.service().delete_totp_account(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tempfile::tempdir;
    use vericode_core::{
        CodeType, EmailSecurityMode, ModuleState, RuleExtractConfig, RuleMatchCondition,
    };
    use vericode_storage::InMemorySecretStore;

    async fn test_state() -> (AppState, tempfile::TempDir) {
        let dir = tempdir().expect("tempdir");
        let storage = StorageService::connect_with_secret_store(
            dir.path(),
            Arc::new(InMemorySecretStore::new()),
        )
        .await
        .expect("storage");
        (AppState::for_testing(storage), dir)
    }

    #[tokio::test]
    async fn bootstrap_info_lists_all_seven_core_modules_with_ready_storage() {
        let (state, _dir) = test_state().await;
        let info = state.bootstrap_info();
        assert_eq!(info.app_name, "Vericode");
        assert_eq!(info.lan_default_port, 18765);
        assert_eq!(info.otp_default_ttl_minutes, 10);
        assert_eq!(info.modules.len(), 7);
        assert_eq!(info.modules[0].module, "storage");
        assert_eq!(info.modules[0].state, ModuleState::Ready);
    }

    #[tokio::test]
    async fn handle_ping_returns_echo_and_rejects_blank() {
        let (state, _dir) = test_state().await;
        let ok = state
            .handle_ping(PingRequest {
                message: "health-check".to_string(),
            })
            .unwrap();
        assert_eq!(ok.echo, "health-check");

        let err = state
            .handle_ping(PingRequest {
                message: "".to_string(),
            })
            .unwrap_err();
        assert_eq!(err.code(), "INVALID_INPUT");
    }

    #[tokio::test]
    async fn app_state_roundtrips_mailbox_crud() {
        let (state, _dir) = test_state().await;
        let created = state
            .create_email_account(CreateEmailAccountInput {
                name: "Test".to_string(),
                email_address: "test@example.com".to_string(),
                imap_host: "imap.example.com".to_string(),
                imap_port: 993,
                security_mode: EmailSecurityMode::Tls,
                proxy_mode: vericode_core::EmailProxyMode::None,
                proxy_host: None,
                proxy_port: None,
                username: "test@example.com".to_string(),
                password: "secret-app-password".to_string(),
                enabled: true,
            })
            .await
            .expect("create");
        assert_eq!(state.list_email_accounts().await.unwrap().len(), 1);
        state.delete_email_account(&created.id).await.expect("delete");
        assert!(state.list_email_accounts().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn app_state_saves_tests_and_rolls_back_local_rules_without_ai() {
        let (state, _dir) = test_state().await;
        let saved = state
            .save_parsing_rule(SaveParsingRuleInput {
                id: None,
                rule_name: "local_bank_otp".to_string(),
                source_label: "otp@bank.example".to_string(),
                status: RuleStatus::Enabled,
                match_cond: RuleMatchCondition {
                    sender_pattern: Some(r"otp@bank\.example".to_string()),
                    subject_pattern: Some("安全验证".to_string()),
                    body_anchors: vec!["验证码为".to_string()],
                },
                extract: RuleExtractConfig {
                    pattern: r"验证码为[:：]?\s*(\d{6})".to_string(),
                    capture_group: 1,
                    code_type: CodeType::Numeric,
                    code_length: Some(6),
                },
                expires_minutes: Some(5),
                confidence: 0.98,
                created_source: "manual".to_string(),
            })
            .await
            .expect("save rule");

        let report = state
            .test_parsing_rule(TestParsingRuleInput {
                rule_id: Some(saved.id.clone()),
                rule_name: None,
                match_cond: None,
                extract: None,
                expires_minutes: None,
                confidence: None,
                sender: "otp@bank.example".to_string(),
                subject: "账户安全验证".to_string(),
                body: "本次验证码为：739104，5分钟内有效。".to_string(),
            })
            .await
            .expect("test rule");

        assert!(report.passed);
        assert_eq!(report.extracted_code.as_deref(), Some("739104"));
        assert!(report.auto_enable_eligible);
    }
}

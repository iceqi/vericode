use crate::ai::AiRuntime;
use crate::notification::NotificationRuntime;
use crate::rules::RuleRuntime;
use chrono::{Duration as ChronoDuration, Utc};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use vericode_core::{
    CreateOtpRecordInput, EmailAccount, EmailConnectionTestInput, EmailConnectionTestResult,
    EmailSyncStatus, ModuleHealth, ModuleState, OtpSourceType, Redacted, VericodeError,
    VericodeResult,
};
use vericode_email_engine::{
    connect_and_login, next_backoff_secs, sync_folder_once, test_imap_connection,
    ImapConnectionParams, DEFAULT_FOLDER, IDLE_RENEWAL_TIMEOUT, POLL_FALLBACK_INTERVAL,
};
use vericode_storage::StorageService;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListenerSignal {
    Run,
    SyncNow(u64),
    Stop,
}

#[derive(Debug, Clone)]
pub struct EmailRuntime {
    tasks: Arc<Mutex<HashMap<String, watch::Sender<ListenerSignal>>>>,
    sync_counter: Arc<Mutex<u64>>,
}

impl Default for EmailRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl EmailRuntime {
    pub fn new() -> Self {
        Self {
            tasks: Arc::new(Mutex::new(HashMap::new())),
            sync_counter: Arc::new(Mutex::new(0)),
        }
    }

    pub fn health(&self) -> ModuleHealth {
        let active = self.tasks.lock().map(|m| m.len()).unwrap_or(0);
        ModuleHealth {
            module: "email-engine".to_string(),
            state: if active > 0 {
                ModuleState::Ready
            } else {
                ModuleState::Idle
            },
            detail: Some(format!("{active} active listeners")),
        }
    }

    /// Starts listeners for all enabled mailboxes (independent of whether frontend is open).
    pub async fn start_enabled_accounts(
        &self,
        storage: StorageService,
        rules: RuleRuntime,
        ai: AiRuntime,
        notification: NotificationRuntime,
    ) -> VericodeResult<()> {
        let accounts = storage.list_email_accounts().await?;
        for account in accounts {
            if account.enabled {
                self.start_account_listener(
                    account,
                    storage.clone(),
                    rules.clone(),
                    ai.clone(),
                    notification.clone(),
                );
            }
        }
        Ok(())
    }

    pub fn reconcile_account(
        &self,
        account: EmailAccount,
        storage: StorageService,
        rules: RuleRuntime,
        ai: AiRuntime,
        notification: NotificationRuntime,
    ) {
        self.stop_account(&account.id);
        if account.enabled {
            self.start_account_listener(account, storage, rules, ai, notification);
        }
    }

    pub fn stop_account(&self, account_id: &str) {
        if let Ok(mut guard) = self.tasks.lock() {
            if let Some(tx) = guard.remove(account_id) {
                let _ = tx.send(ListenerSignal::Stop);
            }
        }
    }

    pub fn trigger_sync_now(&self, account_id: &str) -> VericodeResult<()> {
        let next_tick = {
            let mut c = self
                .sync_counter
                .lock()
                .map_err(|_| VericodeError::Internal("Sync counter lock poisoned".to_string()))?;
            *c = c.wrapping_add(1);
            *c
        };

        let guard = self
            .tasks
            .lock()
            .map_err(|_| VericodeError::Internal("Email listener map lock poisoned".to_string()))?;

        if let Some(tx) = guard.get(account_id) {
            let _ = tx.send(ListenerSignal::SyncNow(next_tick));
            Ok(())
        } else {
            Err(VericodeError::InvalidInput(
                "Mailbox listener is not currently enabled".to_string(),
            ))
        }
    }

    pub async fn test_connection(
        &self,
        storage: &StorageService,
        input: EmailConnectionTestInput,
    ) -> VericodeResult<EmailConnectionTestResult> {
        let params = if let Some(account_id) = input.account_id.as_deref() {
            let account = storage.get_email_account(account_id).await?;
            let password = if let Some(raw_pw) = input.password.filter(|p| !p.trim().is_empty()) {
                Redacted::new(raw_pw)
            } else {
                storage.read_email_password(account_id).await?
            };
            let proxy_mode = input.proxy_mode.unwrap_or(account.proxy_mode);
            let proxy_host = if input.proxy_mode.is_some() {
                input.proxy_host
            } else {
                input.proxy_host.or(account.proxy_host)
            };
            let proxy_port = if input.proxy_mode.is_some() {
                input.proxy_port
            } else {
                input.proxy_port.or(account.proxy_port)
            };
            ImapConnectionParams {
                host: input.imap_host.unwrap_or(account.imap_host),
                port: input.imap_port.unwrap_or(account.imap_port),
                security_mode: input.security_mode.unwrap_or(account.security_mode),
                proxy_mode,
                proxy_host,
                proxy_port,
                username: input.username.unwrap_or(account.username),
                password,
            }
        } else {
            let host = input
                .imap_host
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VericodeError::InvalidInput("IMAP server host is required".to_string())
                })?;
            let port = input.imap_port.filter(|&p| p > 0).ok_or_else(|| {
                VericodeError::InvalidInput("Valid IMAP port is required".to_string())
            })?;
            let security_mode = input.security_mode.unwrap_or(vericode_core::EmailSecurityMode::Tls);
            let username = input
                .username
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VericodeError::InvalidInput("IMAP username is required".to_string())
                })?;
            let password = input
                .password
                .filter(|p| !p.trim().is_empty())
                .ok_or_else(|| {
                    VericodeError::InvalidInput("IMAP app password is required".to_string())
                })?;

            ImapConnectionParams {
                host,
                port,
                security_mode,
                proxy_mode: input.proxy_mode.unwrap_or_default(),
                proxy_host: input.proxy_host,
                proxy_port: input.proxy_port,
                username,
                password: Redacted::new(password),
            }
        };

        test_imap_connection(&params).await
    }

    fn start_account_listener(
        &self,
        account: EmailAccount,
        storage: StorageService,
        rules: RuleRuntime,
        ai: AiRuntime,
        notification: NotificationRuntime,
    ) {
        let (tx, rx) = watch::channel(ListenerSignal::Run);
        let account_id = account.id.clone();

        if let Ok(mut guard) = self.tasks.lock() {
            if let Some(prev) = guard.insert(account_id.clone(), tx) {
                let _ = prev.send(ListenerSignal::Stop);
            }
        }

        let tasks_ref = self.tasks.clone();
        tauri::async_runtime::spawn(async move {
            run_mailbox_listener_loop(account, storage, rules, ai, notification, rx).await;
            if let Ok(mut guard) = tasks_ref.lock() {
                // Only remove if this channel has already stopped.
                if let Some(current_tx) = guard.get(&account_id) {
                    if *current_tx.borrow() == ListenerSignal::Stop {
                        guard.remove(&account_id);
                    }
                }
            }
        });
    }
}

async fn run_mailbox_listener_loop(
    account: EmailAccount,
    storage: StorageService,
    rules: RuleRuntime,
    ai: AiRuntime,
    notification: NotificationRuntime,
    mut signal_rx: watch::Receiver<ListenerSignal>,
) {
    let mut backoff_attempt: u32 = 0;

    loop {
        if *signal_rx.borrow() == ListenerSignal::Stop {
            break;
        }

        let _ = storage
            .update_email_listen_status(&account.id, EmailSyncStatus::Connecting, None)
            .await;

        let password = match storage.read_email_password(&account.id).await {
            Ok(pw) => pw,
            Err(err) => {
                let msg = format!("Credential unavailable: {err}");
                let _ = storage
                    .update_email_listen_status(&account.id, EmailSyncStatus::Error, Some(&msg))
                    .await;
                if wait_backoff_or_signal(&mut signal_rx, backoff_attempt).await {
                    break;
                }
                backoff_attempt = backoff_attempt.saturating_add(1);
                continue;
            }
        };

        let params = ImapConnectionParams {
            host: account.imap_host.clone(),
            port: account.imap_port,
            security_mode: account.security_mode,
            proxy_mode: account.proxy_mode,
            proxy_host: account.proxy_host.clone(),
            proxy_port: account.proxy_port,
            username: account.username.clone(),
            password,
        };

        let mut session = match connect_and_login(&params).await {
            Ok(s) => {
                backoff_attempt = 0;
                s
            }
            Err(err) => {
                let msg = err.to_string();
                tracing::warn!(account_id = %account.id, error = %msg, "IMAP connection failed");
                let _ = storage
                    .update_email_listen_status(&account.id, EmailSyncStatus::Error, Some(&msg))
                    .await;
                if wait_backoff_or_signal(&mut signal_rx, backoff_attempt).await {
                    break;
                }
                backoff_attempt = backoff_attempt.saturating_add(1);
                continue;
            }
        };

        let supports_idle = session
            .capabilities()
            .await
            .map(|caps| caps.has_str("IDLE"))
            .unwrap_or(false);

        let mut use_idle = supports_idle;

        loop {
            if *signal_rx.borrow() == ListenerSignal::Stop {
                let _ = session.logout().await;
                return;
            }

            if let Err(err) =
                sync_and_extract(&account, &mut session, &storage, &rules, &ai, &notification).await
            {
                let msg = err.to_string();
                tracing::warn!(account_id = %account.id, error = %msg, "IMAP sync cycle failed");
                let _ = storage
                    .update_email_listen_status(&account.id, EmailSyncStatus::Error, Some(&msg))
                    .await;
                let _ = session.logout().await;
                break;
            }

            if use_idle {
                let _ = storage
                    .update_email_listen_status(&account.id, EmailSyncStatus::Listening, None)
                    .await;

                let mut idle = session.idle();
                if let Err(err) = idle.init().await {
                    tracing::warn!(
                        account_id = %account.id,
                        error = %err,
                        "IMAP IDLE init failed; switching to polling fallback"
                    );
                    use_idle = false;
                    match idle.done().await {
                        Ok(restored) => session = restored,
                        Err(_) => break,
                    }
                    continue;
                }

                let (idle_wait, interrupt) = idle.wait_with_timeout(IDLE_RENEWAL_TIMEOUT);
                let stop_requested = tokio::select! {
                    _ = idle_wait => false,
                    changed = signal_rx.changed() => {
                        drop(interrupt);
                        changed.is_err() || *signal_rx.borrow() == ListenerSignal::Stop
                    }
                };

                match idle.done().await {
                    Ok(restored) => session = restored,
                    Err(err) => {
                        let msg = format!("IMAP IDLE interrupted: {err}");
                        let _ = storage
                            .update_email_listen_status(
                                &account.id,
                                EmailSyncStatus::Error,
                                Some(&msg),
                            )
                            .await;
                        break;
                    }
                }

                if stop_requested {
                    let _ = session.logout().await;
                    return;
                }
            } else {
                let _ = storage
                    .update_email_listen_status(&account.id, EmailSyncStatus::Polling, None)
                    .await;

                let stop_requested = tokio::select! {
                    _ = tokio::time::sleep(POLL_FALLBACK_INTERVAL) => false,
                    changed = signal_rx.changed() => {
                        changed.is_err() || *signal_rx.borrow() == ListenerSignal::Stop
                    }
                };

                if stop_requested {
                    let _ = session.logout().await;
                    return;
                }
            }
        }

        if wait_backoff_or_signal(&mut signal_rx, backoff_attempt).await {
            break;
        }
        backoff_attempt = backoff_attempt.saturating_add(1);
    }
}

async fn sync_and_extract(
    account: &EmailAccount,
    session: &mut vericode_email_engine::ImapSession,
    storage: &StorageService,
    rules: &RuleRuntime,
    ai: &AiRuntime,
    notification: &NotificationRuntime,
) -> VericodeResult<()> {
    let cursor = storage
        .get_email_cursor(&account.id, DEFAULT_FOLDER)
        .await?;
    let batch = sync_folder_once(session, DEFAULT_FOLDER, cursor.as_ref()).await?;

    storage
        .upsert_email_cursor(
            &account.id,
            DEFAULT_FOLDER,
            batch.uidvalidity,
            batch.new_last_uid,
        )
        .await?;

    if batch.emails.is_empty() {
        return Ok(());
    }

    let settings = storage.get_app_settings().await?;
    let default_ttl = settings.otp_retention_minutes;

    for email in batch.emails {
        // 1. Saved local rules (exact -> general): zero AI calls on hit.
        if let Some(hit) = rules.extract_saved_rules(&email, default_ttl) {
            if let Some(rule_id) = hit.rule_id.as_deref() {
                let _ = storage.record_rule_hit(rule_id).await;
            }
            let record = persist_extracted_otp(
                storage,
                account,
                &email,
                hit.code,
                hit.expires_minutes,
                hit.rule_id,
            )
            .await?;
            notification.dispatch_new_otp(&record, &settings);
            tracing::info!(
                account_id = %account.id,
                uid = email.uid,
                strategy = ?hit.strategy,
                "Extracted verification code using local rule"
            );
            continue;
        }

        // 2. Local heuristic candidate check (works completely offline without AI).
        let heuristic_hit = rules.extract_heuristic(&email, default_ttl);
        let heuristic_code_hint = heuristic_hit.as_ref().map(|h| h.code.as_str());

        // 3. Optional AI self-learning when no saved local rule matched and email has OTP signals.
        let mut learned_saved = false;
        if heuristic_hit.is_some() || rules.email_has_otp_signal(&email) {
            match ai
                .try_learn_rule(storage, rules, &email, heuristic_code_hint, default_ttl)
                .await
            {
                Ok(Some(outcome)) if outcome.verification.passed => {
                    if let Some(code) = outcome.verification.extracted_code {
                        let ttl = outcome.verification.expires_minutes.unwrap_or(default_ttl);
                        let rule_id = outcome.rule.as_ref().map(|r| r.id.clone());
                        let record =
                            persist_extracted_otp(storage, account, &email, code, ttl, rule_id)
                                .await?;
                        notification.dispatch_new_otp(&record, &settings);
                        learned_saved = true;
                        tracing::info!(
                            account_id = %account.id,
                            uid = email.uid,
                            status = %outcome.status,
                            "Extracted verification code via AI-learned rule"
                        );
                    }
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(
                        account_id = %account.id,
                        uid = email.uid,
                        error = %err,
                        "AI learning unavailable; falling back to local recognizer"
                    );
                }
            }
        }

        // 4. Fallback to built-in heuristic recognizer if AI did not produce/save a result.
        if !learned_saved {
            if let Some(hit) = heuristic_hit {
                let record = persist_extracted_otp(
                    storage,
                    account,
                    &email,
                    hit.code,
                    hit.expires_minutes,
                    None,
                )
                .await?;
                notification.dispatch_new_otp(&record, &settings);
                tracing::info!(
                    account_id = %account.id,
                    uid = email.uid,
                    "Extracted verification code via built-in heuristic"
                );
            }
        }
    }

    Ok(())
}

async fn persist_extracted_otp(
    storage: &StorageService,
    account: &EmailAccount,
    email: &vericode_core::NormalizedEmail,
    code: String,
    expires_minutes: u32,
    rule_id: Option<String>,
) -> VericodeResult<vericode_core::OtpRecord> {
    let expires_at = Utc::now() + ChronoDuration::minutes(i64::from(expires_minutes));
    storage
        .insert_otp_record(CreateOtpRecordInput {
            code,
            source_type: OtpSourceType::Email,
            source_name: account.email_address.clone(),
            sender: email.sender_display.clone(),
            subject: if email.subject.is_empty() {
                None
            } else {
                Some(email.subject.clone())
            },
            received_at: email.received_at,
            expires_at,
            email_account_id: Some(account.id.clone()),
            rule_id,
        })
        .await
}

/// Sleeps with exponential backoff; returns `true` if listener should stop.
async fn wait_backoff_or_signal(
    signal_rx: &mut watch::Receiver<ListenerSignal>,
    attempt: u32,
) -> bool {
    let delay = Duration::from_secs(next_backoff_secs(attempt));
    tokio::select! {
        _ = tokio::time::sleep(delay) => *signal_rx.borrow() == ListenerSignal::Stop,
        changed = signal_rx.changed() => {
            changed.is_err() || *signal_rx.borrow() == ListenerSignal::Stop
        }
    }
}

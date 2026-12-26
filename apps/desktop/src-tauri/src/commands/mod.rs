use crate::services::AppState;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_clipboard_manager::ClipboardExt;
use vericode_core::{
    AiConnectionTestInput, AiConnectionTestResult, AiLearningLogEntry, AiLearningStats, AiProvider,
    AppBootstrapInfo, AppSettings, CreateAiProviderInput, CreateEmailAccountInput,
    CreateTotpAccountInput, EmailAccount, EmailConnectionTestInput, EmailConnectionTestResult,
    ErrorEnvelope, LanServerStatus, LearnRuleFromSampleInput, LearnRuleOutcome,
    NetworkInterfaceInfo, OtpRecord, PairedDevice, PairingSessionInfo, ParsingRuleSummary,
    ParsingRuleVersion, RuleStatus, RuleVerificationReport, SaveParsingRuleInput,
    TestParsingRuleInput, TotpAccount, UpdateAiProviderInput, UpdateAppSettingsInput,
    UpdateEmailAccountInput, UpdateTotpAccountInput, VericodeError,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PingRequest {
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PingResponse {
    pub echo: String,
    pub server_time_utc: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleEmailAccountRequest {
    pub id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRuleStatusRequest {
    pub id: String,
    pub status: RuleStatus,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackRuleRequest {
    pub rule_id: String,
    pub target_version: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleDeviceReceiveRequest {
    pub id: String,
    pub allow_receive: bool,
}

/// Returns application metadata and module health without exposing sensitive data.
#[tauri::command]
pub fn get_app_bootstrap(state: State<'_, AppState>) -> Result<AppBootstrapInfo, ErrorEnvelope> {
    Ok(state.bootstrap_info())
}

/// Verifies bidirectional Vue <-> Rust IPC and unified ErrorEnvelope handling.
#[tauri::command]
pub fn ping_backend(
    state: State<'_, AppState>,
    request: PingRequest,
) -> Result<PingResponse, ErrorEnvelope> {
    state.handle_ping(request).map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn get_app_settings(state: State<'_, AppState>) -> Result<AppSettings, ErrorEnvelope> {
    state.get_app_settings().await.map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn update_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateAppSettingsInput,
) -> Result<AppSettings, ErrorEnvelope> {
    let saved = state
        .update_app_settings(input)
        .await
        .map_err(ErrorEnvelope::from)?;

    let autostart = app.autolaunch();
    let sync_result = if saved.auto_launch {
        autostart.enable()
    } else {
        autostart.disable()
    };
    if let Err(err) = sync_result {
        tracing::warn!(error = %err, "Failed to sync OS autostart state");
    }

    Ok(saved)
}

#[tauri::command]
pub async fn list_email_accounts(
    state: State<'_, AppState>,
) -> Result<Vec<EmailAccount>, ErrorEnvelope> {
    state
        .list_email_accounts()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn create_email_account(
    state: State<'_, AppState>,
    input: CreateEmailAccountInput,
) -> Result<EmailAccount, ErrorEnvelope> {
    state
        .create_email_account(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn update_email_account(
    state: State<'_, AppState>,
    input: UpdateEmailAccountInput,
) -> Result<EmailAccount, ErrorEnvelope> {
    state
        .update_email_account(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn set_email_account_enabled(
    state: State<'_, AppState>,
    request: ToggleEmailAccountRequest,
) -> Result<EmailAccount, ErrorEnvelope> {
    state
        .set_email_account_enabled(&request.id, request.enabled)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn delete_email_account(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    state
        .delete_email_account(&id)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn test_email_connection(
    state: State<'_, AppState>,
    input: EmailConnectionTestInput,
) -> Result<EmailConnectionTestResult, ErrorEnvelope> {
    state
        .test_email_connection(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub fn sync_email_account_now(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    state.sync_email_account_now(&id).map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn list_otp_records(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<OtpRecord>, ErrorEnvelope> {
    state
        .list_active_otp_records(limit)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn mark_otp_copied(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    state.mark_otp_copied(&id).await.map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn copy_otp_code(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    let code = state
        .get_otp_code_for_copy(&id)
        .await
        .map_err(ErrorEnvelope::from)?;
    app.clipboard()
        .write_text(code)
        .map_err(|err| ErrorEnvelope::from(VericodeError::Internal(format!("Clipboard write failed: {err}"))))?;
    Ok(())
}

#[tauri::command]
pub async fn delete_otp_record(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    state
        .delete_otp_record(&id)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn cleanup_expired_otps(state: State<'_, AppState>) -> Result<u64, ErrorEnvelope> {
    state
        .cleanup_expired_otps()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub fn get_notch_otp(state: State<'_, AppState>) -> Result<Option<OtpRecord>, ErrorEnvelope> {
    Ok(state.current_notch_otp())
}

#[tauri::command]
pub fn hide_notch_hud(state: State<'_, AppState>) -> Result<(), ErrorEnvelope> {
    state.hide_notch_hud();
    Ok(())
}

#[tauri::command]
pub async fn preview_notch_hud(state: State<'_, AppState>) -> Result<OtpRecord, ErrorEnvelope> {
    state
        .preview_notch_hud()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub fn get_popup_otp(state: State<'_, AppState>) -> Result<Option<OtpRecord>, ErrorEnvelope> {
    Ok(state.current_popup_otp())
}

#[tauri::command]
pub fn hide_otp_popup(state: State<'_, AppState>) -> Result<(), ErrorEnvelope> {
    state.hide_otp_popup();
    Ok(())
}

#[tauri::command]
pub async fn preview_otp_popup(state: State<'_, AppState>) -> Result<OtpRecord, ErrorEnvelope> {
    state
        .preview_otp_popup()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub fn play_notification_sound(state: State<'_, AppState>) -> Result<(), ErrorEnvelope> {
    state.play_notification_sound();
    Ok(())
}

#[tauri::command]
pub fn open_main_window(state: State<'_, AppState>) -> Result<(), ErrorEnvelope> {
    state.open_main_window();
    Ok(())
}

const REPOSITORY_URL: &str = "https://github.com/iceqi/vericode";

/// Opens the official Vericode GitHub repository in the user's default system browser.
#[tauri::command]
pub fn open_repository_url() -> Result<(), ErrorEnvelope> {
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("/usr/bin/open")
        .arg(REPOSITORY_URL)
        .spawn();

    #[cfg(target_os = "windows")]
    let status = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", REPOSITORY_URL])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
    };

    #[cfg(target_os = "linux")]
    let status = std::process::Command::new("xdg-open")
        .arg(REPOSITORY_URL)
        .spawn();

    status.map(|_| ()).map_err(|err| {
        ErrorEnvelope::from(VericodeError::Internal(format!(
            "Failed to open repository URL in browser: {err}"
        )))
    })
}

// --- AI Provider Commands ---

#[tauri::command]
pub async fn list_ai_providers(
    state: State<'_, AppState>,
) -> Result<Vec<AiProvider>, ErrorEnvelope> {
    state.list_ai_providers().await.map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn create_ai_provider(
    state: State<'_, AppState>,
    input: CreateAiProviderInput,
) -> Result<AiProvider, ErrorEnvelope> {
    state
        .create_ai_provider(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn update_ai_provider(
    state: State<'_, AppState>,
    input: UpdateAiProviderInput,
) -> Result<AiProvider, ErrorEnvelope> {
    state
        .update_ai_provider(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn delete_ai_provider(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    state
        .delete_ai_provider(&id)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn test_ai_connection(
    state: State<'_, AppState>,
    input: AiConnectionTestInput,
) -> Result<AiConnectionTestResult, ErrorEnvelope> {
    state
        .test_ai_connection(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn get_ai_learning_stats(
    state: State<'_, AppState>,
) -> Result<AiLearningStats, ErrorEnvelope> {
    state
        .get_ai_learning_stats()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn list_ai_learning_logs(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<AiLearningLogEntry>, ErrorEnvelope> {
    state
        .list_ai_learning_logs(limit)
        .await
        .map_err(ErrorEnvelope::from)
}

// --- Parsing Rule Commands ---

#[tauri::command]
pub async fn list_parsing_rules(
    state: State<'_, AppState>,
) -> Result<Vec<ParsingRuleSummary>, ErrorEnvelope> {
    state
        .list_parsing_rules()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn save_parsing_rule(
    state: State<'_, AppState>,
    input: SaveParsingRuleInput,
) -> Result<ParsingRuleSummary, ErrorEnvelope> {
    state
        .save_parsing_rule(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn set_parsing_rule_status(
    state: State<'_, AppState>,
    request: UpdateRuleStatusRequest,
) -> Result<ParsingRuleSummary, ErrorEnvelope> {
    state
        .set_parsing_rule_status(&request.id, request.status)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn delete_parsing_rule(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    state
        .delete_parsing_rule(&id)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn list_rule_versions(
    state: State<'_, AppState>,
    rule_id: String,
) -> Result<Vec<ParsingRuleVersion>, ErrorEnvelope> {
    state
        .list_rule_versions(&rule_id)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn rollback_parsing_rule(
    state: State<'_, AppState>,
    request: RollbackRuleRequest,
) -> Result<ParsingRuleSummary, ErrorEnvelope> {
    state
        .rollback_parsing_rule(&request.rule_id, request.target_version)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn test_parsing_rule(
    state: State<'_, AppState>,
    input: TestParsingRuleInput,
) -> Result<RuleVerificationReport, ErrorEnvelope> {
    state
        .test_parsing_rule(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn learn_rule_from_sample(
    state: State<'_, AppState>,
    input: LearnRuleFromSampleInput,
) -> Result<LearnRuleOutcome, ErrorEnvelope> {
    state
        .learn_rule_from_sample(input)
        .await
        .map_err(ErrorEnvelope::from)
}

// --- LAN & Paired Device Commands ---

#[tauri::command]
pub fn get_lan_server_status(state: State<'_, AppState>) -> Result<LanServerStatus, ErrorEnvelope> {
    Ok(state.get_lan_server_status())
}

#[tauri::command]
pub fn list_network_interfaces(
    state: State<'_, AppState>,
) -> Result<Vec<NetworkInterfaceInfo>, ErrorEnvelope> {
    Ok(state.list_network_interfaces())
}

#[tauri::command]
pub async fn restart_lan_server(
    state: State<'_, AppState>,
) -> Result<LanServerStatus, ErrorEnvelope> {
    state
        .restart_lan_server()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn start_device_pairing(
    state: State<'_, AppState>,
) -> Result<PairingSessionInfo, ErrorEnvelope> {
    state
        .start_device_pairing()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub fn cancel_device_pairing(state: State<'_, AppState>) -> Result<(), ErrorEnvelope> {
    state.cancel_device_pairing();
    Ok(())
}

#[tauri::command]
pub async fn list_paired_devices(
    state: State<'_, AppState>,
) -> Result<Vec<PairedDevice>, ErrorEnvelope> {
    state
        .list_paired_devices()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn set_device_allow_receive(
    state: State<'_, AppState>,
    request: ToggleDeviceReceiveRequest,
) -> Result<PairedDevice, ErrorEnvelope> {
    state
        .set_device_allow_receive(&request.id, request.allow_receive)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn revoke_device(state: State<'_, AppState>, id: String) -> Result<(), ErrorEnvelope> {
    state.revoke_device(&id).await.map_err(ErrorEnvelope::from)
}

// --- Google Authenticator / TOTP Commands ---

#[tauri::command]
pub async fn list_totp_accounts(
    state: State<'_, AppState>,
) -> Result<Vec<TotpAccount>, ErrorEnvelope> {
    state
        .list_totp_accounts()
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn create_totp_account(
    state: State<'_, AppState>,
    input: CreateTotpAccountInput,
) -> Result<TotpAccount, ErrorEnvelope> {
    state
        .create_totp_account(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn update_totp_account(
    state: State<'_, AppState>,
    input: UpdateTotpAccountInput,
) -> Result<TotpAccount, ErrorEnvelope> {
    state
        .update_totp_account(input)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn delete_totp_account(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), ErrorEnvelope> {
    state
        .delete_totp_account(&id)
        .await
        .map_err(ErrorEnvelope::from)
}

#[tauri::command]
pub async fn copy_totp_code(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<TotpAccount, ErrorEnvelope> {
    let account = state
        .get_totp_account(&id)
        .await
        .map_err(ErrorEnvelope::from)?;
    let code = account.current_code.as_deref().ok_or_else(|| {
        ErrorEnvelope::from(VericodeError::NotFound(
            "TOTP secret missing from OS credential storage".to_string(),
        ))
    })?;
    app.clipboard().write_text(code.to_string()).map_err(|err| {
        ErrorEnvelope::from(VericodeError::Internal(format!(
            "Failed to write TOTP code to clipboard: {err}"
        )))
    })?;
    Ok(account)
}

pub fn validate_ping_message(message: &str) -> Result<String, VericodeError> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err(VericodeError::InvalidInput(
            "Ping message must not be empty".to_string(),
        ));
    }
    if trimmed.len() > 128 {
        return Err(VericodeError::InvalidInput(
            "Ping message exceeds 128 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_ping_with_invalid_input_error() {
        let err = validate_ping_message("   ").unwrap_err();
        let envelope = ErrorEnvelope::from(err);
        assert_eq!(envelope.code, "INVALID_INPUT");
        assert!(!envelope.retryable);
    }

    #[test]
    fn accepts_trimmed_ping_message() {
        let ok = validate_ping_message("  hello vericode  ").unwrap();
        assert_eq!(ok, "hello vericode");
    }
}

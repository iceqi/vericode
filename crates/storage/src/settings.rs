use chrono::Utc;
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use vericode_core::{
    AppSettings, LogLevel, NetworkBindMode, UpdateAppSettingsInput, VericodeError, VericodeResult,
    DEFAULT_LAN_PORT, DEFAULT_OTP_TTL_MINUTES,
};

const KEY_AUTO_LAUNCH: &str = "auto_launch";
const KEY_NOTIFICATIONS_ENABLED: &str = "notifications_enabled";
const KEY_POPUP_ENABLED: &str = "popup_enabled";
const KEY_SOUND_ENABLED: &str = "sound_enabled";
const KEY_NOTCH_HUD_ENABLED: &str = "notch_hud_enabled";
const KEY_OTP_RETENTION_MINUTES: &str = "otp_retention_minutes";
const KEY_LAN_PORT: &str = "lan_port";
const KEY_NETWORK_BIND_MODE: &str = "network_bind_mode";
const KEY_NETWORK_BIND_VALUE: &str = "network_bind_value";
const KEY_LOG_LEVEL: &str = "log_level";

pub fn validate_settings_input(input: &UpdateAppSettingsInput) -> VericodeResult<Option<String>> {
    if !(1..=1440).contains(&input.otp_retention_minutes) {
        return Err(VericodeError::InvalidInput(
            "OTP retention must be between 1 and 1440 minutes".to_string(),
        ));
    }
    if input.lan_port < 1024 {
        return Err(VericodeError::InvalidInput(
            "LAN port must be between 1024 and 65535".to_string(),
        ));
    }

    let trimmed_bind = input
        .network_bind_value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);

    match input.network_bind_mode {
        NetworkBindMode::Auto | NetworkBindMode::AllIpv4 => Ok(None),
        NetworkBindMode::Interface => {
            if trimmed_bind.is_none() {
                return Err(VericodeError::InvalidInput(
                    "Network interface name is required when bind mode is interface".to_string(),
                ));
            }
            Ok(trimmed_bind)
        }
        NetworkBindMode::ManualIp => {
            let ip = trimmed_bind.ok_or_else(|| {
                VericodeError::InvalidInput(
                    "IPv4 address is required when bind mode is manual_ip".to_string(),
                )
            })?;
            ip.parse::<Ipv4Addr>().map_err(|_| {
                VericodeError::InvalidInput("Manual bind IP must be a valid IPv4 address".to_string())
            })?;
            Ok(Some(ip))
        }
    }
}

pub async fn load_app_settings(pool: &SqlitePool, data_dir: &str) -> VericodeResult<AppSettings> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM app_settings")
        .fetch_all(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to load app settings: {err}")))?;

    let map: HashMap<String, String> = rows.into_iter().collect();

    let auto_launch = map
        .get(KEY_AUTO_LAUNCH)
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(false);
    let notifications_enabled = map
        .get(KEY_NOTIFICATIONS_ENABLED)
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(true);
    let popup_enabled = map
        .get(KEY_POPUP_ENABLED)
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(true);
    let sound_enabled = map
        .get(KEY_SOUND_ENABLED)
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(true);
    let notch_hud_enabled = map
        .get(KEY_NOTCH_HUD_ENABLED)
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(true);
    let otp_retention_minutes = map
        .get(KEY_OTP_RETENTION_MINUTES)
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| (1..=1440).contains(v))
        .unwrap_or(DEFAULT_OTP_TTL_MINUTES);
    let lan_port = map
        .get(KEY_LAN_PORT)
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|v| *v >= 1024)
        .unwrap_or(DEFAULT_LAN_PORT);
    let network_bind_mode = map
        .get(KEY_NETWORK_BIND_MODE)
        .map(|v| NetworkBindMode::from_db_str(v))
        .unwrap_or(NetworkBindMode::Auto);
    let network_bind_value = map
        .get(KEY_NETWORK_BIND_VALUE)
        .filter(|v| !v.is_empty())
        .cloned();
    let log_level = map
        .get(KEY_LOG_LEVEL)
        .map(|v| LogLevel::from_db_str(v))
        .unwrap_or(LogLevel::Info);

    Ok(AppSettings {
        auto_launch,
        notifications_enabled,
        popup_enabled,
        sound_enabled,
        notch_hud_enabled,
        otp_retention_minutes,
        lan_port,
        network_bind_mode,
        network_bind_value,
        log_level,
        data_dir: data_dir.to_string(),
    })
}

pub async fn save_app_settings(
    pool: &SqlitePool,
    data_dir: &str,
    input: UpdateAppSettingsInput,
) -> VericodeResult<AppSettings> {
    let bind_value = validate_settings_input(&input)?;
    let now = Utc::now().to_rfc3339();

    let entries = [
        (KEY_AUTO_LAUNCH, input.auto_launch.to_string()),
        (
            KEY_NOTIFICATIONS_ENABLED,
            input.notifications_enabled.to_string(),
        ),
        (KEY_POPUP_ENABLED, input.popup_enabled.to_string()),
        (KEY_SOUND_ENABLED, input.sound_enabled.to_string()),
        (
            KEY_NOTCH_HUD_ENABLED,
            input.notch_hud_enabled.to_string(),
        ),
        (
            KEY_OTP_RETENTION_MINUTES,
            input.otp_retention_minutes.to_string(),
        ),
        (KEY_LAN_PORT, input.lan_port.to_string()),
        (
            KEY_NETWORK_BIND_MODE,
            input.network_bind_mode.as_str().to_string(),
        ),
        (
            KEY_NETWORK_BIND_VALUE,
            bind_value.clone().unwrap_or_default(),
        ),
        (KEY_LOG_LEVEL, input.log_level.as_str().to_string()),
    ];

    let mut tx = pool
        .begin()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to start settings transaction: {err}")))?;

    for (key, value) in entries {
        sqlx::query(
            r#"
            INSERT INTO app_settings (key, value, updated_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(key) DO UPDATE SET
                value = excluded.value,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(key)
        .bind(value)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to save app setting {key}: {err}")))?;
    }

    tx.commit()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to commit settings transaction: {err}")))?;

    Ok(AppSettings {
        auto_launch: input.auto_launch,
        notifications_enabled: input.notifications_enabled,
        popup_enabled: input.popup_enabled,
        sound_enabled: input.sound_enabled,
        notch_hud_enabled: input.notch_hud_enabled,
        otp_retention_minutes: input.otp_retention_minutes,
        lan_port: input.lan_port,
        network_bind_mode: input.network_bind_mode,
        network_bind_value: bind_value,
        log_level: input.log_level,
        data_dir: data_dir.to_string(),
    })
}

use chrono::{DateTime, Duration, Utc};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;
use vericode_core::{PairedDevice, VericodeError, VericodeResult};

const ONLINE_THRESHOLD_SECS: i64 = 180;

#[derive(Debug, FromRow)]
struct DeviceRow {
    id: String,
    name: String,
    platform: String,
    last_ip: Option<String>,
    allow_receive: i64,
    last_seen_at: Option<String>,
    created_at: String,
    updated_at: String,
}

fn parse_utc(raw: &str) -> VericodeResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| VericodeError::Storage(format!("Invalid device UTC timestamp: {err}")))
}

fn row_to_device(row: DeviceRow, now: DateTime<Utc>) -> VericodeResult<PairedDevice> {
    let last_seen_at = match row.last_seen_at.as_deref() {
        Some(ts) => Some(parse_utc(ts)?),
        None => None,
    };
    let online = last_seen_at
        .map(|ts| (now - ts) <= Duration::seconds(ONLINE_THRESHOLD_SECS))
        .unwrap_or(false);

    Ok(PairedDevice {
        id: row.id,
        name: row.name,
        platform: row.platform,
        last_ip: row.last_ip,
        allow_receive: row.allow_receive != 0,
        online,
        last_seen_at,
        created_at: parse_utc(&row.created_at)?,
        updated_at: parse_utc(&row.updated_at)?,
    })
}

pub async fn list_devices(pool: &SqlitePool) -> VericodeResult<Vec<PairedDevice>> {
    let rows: Vec<DeviceRow> = sqlx::query_as(
        r#"
        SELECT id, name, platform, last_ip, allow_receive, last_seen_at, created_at, updated_at
        FROM devices
        ORDER BY updated_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to list paired devices: {err}")))?;

    let now = Utc::now();
    rows.into_iter().map(|r| row_to_device(r, now)).collect()
}

pub async fn get_device(pool: &SqlitePool, id: &str) -> VericodeResult<PairedDevice> {
    let row: Option<DeviceRow> = sqlx::query_as(
        r#"
        SELECT id, name, platform, last_ip, allow_receive, last_seen_at, created_at, updated_at
        FROM devices
        WHERE id = ?1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to fetch device: {err}")))?;

    match row {
        Some(found) => row_to_device(found, Utc::now()),
        None => Err(VericodeError::NotFound(format!("Device {id} not found"))),
    }
}

/// Atomically registers a newly paired mobile device and stores ONLY its SHA-256 token hash.
pub async fn create_paired_device(
    pool: &SqlitePool,
    name: &str,
    platform: &str,
    last_ip: Option<&str>,
    token_hash: &str,
) -> VericodeResult<PairedDevice> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(VericodeError::InvalidInput(
            "Device name must not be empty".to_string(),
        ));
    }

    let device_id = Uuid::now_v7().to_string();
    let token_id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let clean_platform = if platform.trim().is_empty() {
        "android"
    } else {
        platform.trim()
    };

    let mut tx = pool
        .begin()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to start device transaction: {err}")))?;

    sqlx::query(
        r#"
        INSERT INTO devices (
            id, name, platform, last_ip, allow_receive, last_seen_at, created_at, updated_at
        )
        VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5, ?5)
        "#,
    )
    .bind(&device_id)
    .bind(clean_name)
    .bind(clean_platform)
    .bind(last_ip)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to insert paired device: {err}")))?;

    sqlx::query(
        r#"
        INSERT INTO device_tokens (id, device_id, token_hash, revoked_at, created_at)
        VALUES (?1, ?2, ?3, NULL, ?4)
        "#,
    )
    .bind(&token_id)
    .bind(&device_id)
    .bind(token_hash)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to store device token hash: {err}")))?;

    tx.commit()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to commit device transaction: {err}")))?;

    get_device(pool, &device_id).await
}

/// Verifies a device ID + SHA-256 token hash against active non-revoked tokens and updates last_seen/IP.
pub async fn authenticate_device(
    pool: &SqlitePool,
    device_id: &str,
    token_hash: &str,
    peer_ip: Option<&str>,
) -> VericodeResult<Option<PairedDevice>> {
    let row: Option<DeviceRow> = sqlx::query_as(
        r#"
        SELECT d.id, d.name, d.platform, d.last_ip, d.allow_receive,
               d.last_seen_at, d.created_at, d.updated_at
        FROM devices d
        INNER JOIN device_tokens t ON t.device_id = d.id
        WHERE d.id = ?1
          AND t.token_hash = ?2
          AND t.revoked_at IS NULL
        LIMIT 1
        "#,
    )
    .bind(device_id)
    .bind(token_hash)
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to authenticate device token: {err}")))?;

    let Some(mut found) = row else {
        return Ok(None);
    };

    let now = Utc::now();
    let now_str = now.to_rfc3339();
    sqlx::query(
        r#"
        UPDATE devices
        SET last_ip = COALESCE(?1, last_ip),
            last_seen_at = ?2,
            updated_at = ?2
        WHERE id = ?3
        "#,
    )
    .bind(peer_ip)
    .bind(&now_str)
    .bind(device_id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to update device last_seen: {err}")))?;

    if let Some(ip) = peer_ip {
        found.last_ip = Some(ip.to_string());
    }
    found.last_seen_at = Some(now_str);

    Ok(Some(row_to_device(found, now)?))
}

pub async fn set_device_allow_receive(
    pool: &SqlitePool,
    device_id: &str,
    allow_receive: bool,
) -> VericodeResult<PairedDevice> {
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE devices SET allow_receive = ?1, updated_at = ?2 WHERE id = ?3",
    )
    .bind(if allow_receive { 1_i64 } else { 0_i64 })
    .bind(&now)
    .bind(device_id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to update device receive flag: {err}")))?;

    if res.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "Device {device_id} not found"
        )));
    }

    get_device(pool, device_id).await
}

/// Revokes all tokens for the device and removes the device pairing atomically.
pub async fn revoke_and_delete_device(pool: &SqlitePool, device_id: &str) -> VericodeResult<()> {
    let now = Utc::now().to_rfc3339();
    let mut tx = pool
        .begin()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to start revoke transaction: {err}")))?;

    sqlx::query("UPDATE device_tokens SET revoked_at = ?1 WHERE device_id = ?2 AND revoked_at IS NULL")
        .bind(&now)
        .bind(device_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to revoke device tokens: {err}")))?;

    let res = sqlx::query("DELETE FROM devices WHERE id = ?1")
        .bind(device_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to delete device: {err}")))?;

    if res.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "Device {device_id} not found"
        )));
    }

    tx.commit()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to commit revoke transaction: {err}")))?;

    Ok(())
}

/// Inserts a LAN message_id for idempotent deduplication.
/// Returns `Ok(true)` if this is a brand-new message_id, `Ok(false)` if already seen.
pub async fn record_message_delivery(
    pool: &SqlitePool,
    message_id: &str,
    device_id: Option<&str>,
    message_type: &str,
    expires_at: DateTime<Utc>,
) -> VericodeResult<bool> {
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    let res = sqlx::query(
        r#"
        INSERT OR IGNORE INTO message_delivery_logs (
            id, message_id, device_id, message_type, received_at, expires_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        "#,
    )
    .bind(&id)
    .bind(message_id)
    .bind(device_id)
    .bind(message_type)
    .bind(&now)
    .bind(expires_at.to_rfc3339())
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to log message delivery: {err}")))?;

    Ok(res.rows_affected() > 0)
}

pub async fn cleanup_expired_delivery_logs(
    pool: &SqlitePool,
    now: DateTime<Utc>,
) -> VericodeResult<u64> {
    let res = sqlx::query("DELETE FROM message_delivery_logs WHERE expires_at <= ?1")
        .bind(now.to_rfc3339())
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to clean delivery logs: {err}")))?;
    Ok(res.rows_affected())
}

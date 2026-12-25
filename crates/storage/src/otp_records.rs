use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;
use vericode_core::{
    CreateOtpRecordInput, OtpRecord, OtpSourceType, VericodeError, VericodeResult,
};

#[derive(Debug, FromRow)]
struct OtpRecordRow {
    id: String,
    code: String,
    source_type: String,
    source_name: String,
    sender: String,
    subject: Option<String>,
    received_at: String,
    expires_at: String,
    copied: i64,
    email_account_id: Option<String>,
    rule_id: Option<String>,
}

fn parse_utc(raw: &str) -> VericodeResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| VericodeError::Storage(format!("Invalid OTP UTC timestamp: {err}")))
}

fn source_type_to_str(source: OtpSourceType) -> &'static str {
    match source {
        OtpSourceType::Email => "email",
        OtpSourceType::Sms => "sms",
    }
}

fn source_type_from_str(raw: &str) -> OtpSourceType {
    match raw {
        "sms" => OtpSourceType::Sms,
        _ => OtpSourceType::Email,
    }
}

fn row_to_record(row: OtpRecordRow) -> VericodeResult<OtpRecord> {
    Ok(OtpRecord {
        id: row.id,
        code: row.code,
        source_type: source_type_from_str(&row.source_type),
        source_name: row.source_name,
        sender: row.sender,
        subject: row.subject,
        received_at: parse_utc(&row.received_at)?,
        expires_at: parse_utc(&row.expires_at)?,
        copied: row.copied != 0,
        email_account_id: row.email_account_id,
        rule_id: row.rule_id,
    })
}

pub async fn insert_otp_record(
    pool: &SqlitePool,
    input: CreateOtpRecordInput,
) -> VericodeResult<OtpRecord> {
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO otp_records (
            id, code, source_type, source_name, sender, subject,
            received_at, expires_at, copied, email_account_id, rule_id, created_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?10, ?11)
        "#,
    )
    .bind(&id)
    .bind(&input.code)
    .bind(source_type_to_str(input.source_type))
    .bind(&input.source_name)
    .bind(&input.sender)
    .bind(&input.subject)
    .bind(input.received_at.to_rfc3339())
    .bind(input.expires_at.to_rfc3339())
    .bind(&input.email_account_id)
    .bind(&input.rule_id)
    .bind(&now)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to save OTP record: {err}")))?;

    Ok(OtpRecord {
        id,
        code: input.code,
        source_type: input.source_type,
        source_name: input.source_name,
        sender: input.sender,
        subject: input.subject,
        received_at: input.received_at,
        expires_at: input.expires_at,
        copied: false,
        email_account_id: input.email_account_id,
        rule_id: input.rule_id,
    })
}

pub async fn list_active_otp_records(
    pool: &SqlitePool,
    now: DateTime<Utc>,
    limit: i64,
) -> VericodeResult<Vec<OtpRecord>> {
    let rows: Vec<OtpRecordRow> = sqlx::query_as(
        r#"
        SELECT id, code, source_type, source_name, sender, subject,
               received_at, expires_at, copied, email_account_id, rule_id
        FROM otp_records
        WHERE expires_at > ?1
        ORDER BY received_at DESC
        LIMIT ?2
        "#,
    )
    .bind(now.to_rfc3339())
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to list OTP records: {err}")))?;

    rows.into_iter().map(row_to_record).collect()
}

pub async fn mark_otp_copied(pool: &SqlitePool, id: &str) -> VericodeResult<()> {
    let result = sqlx::query("UPDATE otp_records SET copied = 1 WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to mark OTP copied: {err}")))?;

    if result.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "OTP record {id} not found"
        )));
    }
    Ok(())
}

pub async fn delete_otp_record(pool: &SqlitePool, id: &str) -> VericodeResult<()> {
    let result = sqlx::query("DELETE FROM otp_records WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to delete OTP record: {err}")))?;

    if result.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "OTP record {id} not found"
        )));
    }
    Ok(())
}

pub async fn get_otp_record(pool: &SqlitePool, id: &str) -> VericodeResult<OtpRecord> {
    let row: Option<OtpRecordRow> = sqlx::query_as(
        r#"
        SELECT id, code, source_type, source_name, sender, subject,
               received_at, expires_at, copied, email_account_id, rule_id
        FROM otp_records
        WHERE id = ?1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to fetch OTP record: {err}")))?;

    match row {
        Some(found) => row_to_record(found),
        None => Err(VericodeError::NotFound(format!(
            "OTP record {id} not found"
        ))),
    }
}

pub async fn delete_expired_otp_records(
    pool: &SqlitePool,
    now: DateTime<Utc>,
) -> VericodeResult<u64> {
    let result = sqlx::query("DELETE FROM otp_records WHERE expires_at <= ?1")
        .bind(now.to_rfc3339())
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to clean expired OTPs: {err}")))?;

    Ok(result.rows_affected())
}

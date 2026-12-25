use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;
use vericode_core::{EmailCursor, VericodeError, VericodeResult};

#[derive(Debug, FromRow)]
struct EmailCursorRow {
    account_id: String,
    folder: String,
    uidvalidity: Option<i64>,
    last_uid: i64,
    updated_at: String,
}

fn parse_utc(raw: &str) -> VericodeResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| VericodeError::Storage(format!("Invalid cursor UTC timestamp: {err}")))
}

pub async fn get_email_cursor(
    pool: &SqlitePool,
    account_id: &str,
    folder: &str,
) -> VericodeResult<Option<EmailCursor>> {
    let row: Option<EmailCursorRow> = sqlx::query_as(
        r#"
        SELECT account_id, folder, uidvalidity, last_uid, updated_at
        FROM email_cursors
        WHERE account_id = ?1 AND folder = ?2
        "#,
    )
    .bind(account_id)
    .bind(folder)
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to load email cursor: {err}")))?;

    match row {
        Some(r) => Ok(Some(EmailCursor {
            account_id: r.account_id,
            folder: r.folder,
            uidvalidity: r.uidvalidity.and_then(|v| u32::try_from(v).ok()),
            last_uid: u32::try_from(r.last_uid).unwrap_or(0),
            updated_at: parse_utc(&r.updated_at)?,
        })),
        None => Ok(None),
    }
}

pub async fn upsert_email_cursor(
    pool: &SqlitePool,
    account_id: &str,
    folder: &str,
    uidvalidity: Option<u32>,
    last_uid: u32,
) -> VericodeResult<EmailCursor> {
    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let id = Uuid::now_v7().to_string();

    sqlx::query(
        r#"
        INSERT INTO email_cursors (id, account_id, folder, uidvalidity, last_uid, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        ON CONFLICT(account_id, folder) DO UPDATE SET
            uidvalidity = excluded.uidvalidity,
            last_uid = excluded.last_uid,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(&id)
    .bind(account_id)
    .bind(folder)
    .bind(uidvalidity.map(i64::from))
    .bind(i64::from(last_uid))
    .bind(&now_str)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to save email cursor: {err}")))?;

    Ok(EmailCursor {
        account_id: account_id.to_string(),
        folder: folder.to_string(),
        uidvalidity,
        last_uid,
        updated_at: now,
    })
}

use crate::secrets::SecretStore;
use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;
use vericode_core::{
    generate_totp, normalize_base32_secret, try_parse_otpauth_uri, CreateTotpAccountInput,
    Redacted, TotpAccount, TotpAlgorithm, UpdateTotpAccountInput, VericodeError, VericodeResult,
};

fn secret_key(id: &str) -> String {
    format!("totp:{id}")
}

fn parse_utc(raw: &str) -> VericodeResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| VericodeError::Storage(format!("Invalid UTC timestamp '{raw}': {err}")))
}

fn validate_digits(digits: u8) -> VericodeResult<u8> {
    if digits == 6 || digits == 8 {
        Ok(digits)
    } else {
        Err(VericodeError::InvalidInput(
            "TOTP digits must be 6 or 8".to_string(),
        ))
    }
}

fn validate_period(period: u32) -> VericodeResult<u32> {
    if (10..=120).contains(&period) {
        Ok(period)
    } else {
        Err(VericodeError::InvalidInput(
            "TOTP period must be between 10 and 120 seconds".to_string(),
        ))
    }
}

fn materialize_account(
    row: &sqlx::sqlite::SqliteRow,
    secrets: &dyn SecretStore,
    now_unix: u64,
) -> VericodeResult<TotpAccount> {
    let id: String = row.try_get("id").map_err(db_err)?;
    let name: String = row.try_get("name").map_err(db_err)?;
    let issuer: String = row.try_get("issuer").map_err(db_err)?;
    let account_name: String = row.try_get("account_name").map_err(db_err)?;
    let digits_i64: i64 = row.try_get("digits").map_err(db_err)?;
    let period_i64: i64 = row.try_get("period_secs").map_err(db_err)?;
    let alg_raw: String = row.try_get("algorithm").map_err(db_err)?;
    let created_raw: String = row.try_get("created_at").map_err(db_err)?;
    let updated_raw: String = row.try_get("updated_at").map_err(db_err)?;

    let digits = u8::try_from(digits_i64).unwrap_or(6);
    let period_secs = u32::try_from(period_i64).unwrap_or(30).clamp(10, 120);
    let algorithm = TotpAlgorithm::from_str_lossy(&alg_raw);

    let secret = secrets.get_secret(&secret_key(&id))?;
    let (has_secret, current_code, remaining_secs) = match secret {
        Some(sec) => {
            let (code, rem) =
                generate_totp(sec.expose(), now_unix, digits, period_secs, algorithm)?;
            (true, Some(code), rem)
        }
        None => {
            let rem = period_secs - ((now_unix % u64::from(period_secs)) as u32);
            (false, None, rem)
        }
    };

    Ok(TotpAccount {
        id,
        name,
        issuer,
        account_name,
        digits,
        period_secs,
        algorithm,
        has_secret,
        current_code,
        remaining_secs,
        created_at: parse_utc(&created_raw)?,
        updated_at: parse_utc(&updated_raw)?,
    })
}

fn db_err(err: sqlx::Error) -> VericodeError {
    VericodeError::Storage(format!("SQLite TOTP operation failed: {err}"))
}

pub async fn list_totp_accounts(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
) -> VericodeResult<Vec<TotpAccount>> {
    let rows = sqlx::query(
        r#"
        SELECT id, name, issuer, account_name, digits, period_secs, algorithm, created_at, updated_at
        FROM totp_accounts
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;

    let now_unix = Utc::now().timestamp().max(0) as u64;
    rows.iter()
        .map(|row| materialize_account(row, secrets, now_unix))
        .collect()
}

pub async fn get_totp_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<TotpAccount> {
    let row = sqlx::query(
        r#"
        SELECT id, name, issuer, account_name, digits, period_secs, algorithm, created_at, updated_at
        FROM totp_accounts
        WHERE id = ?
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| VericodeError::NotFound(format!("TOTP account '{id}' not found")))?;

    let now_unix = Utc::now().timestamp().max(0) as u64;
    materialize_account(&row, secrets, now_unix)
}

pub async fn create_totp_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    input: CreateTotpAccountInput,
) -> VericodeResult<TotpAccount> {
    let (name, issuer, account_name, normalized_secret, digits, period_secs, algorithm) =
        if let Some(parsed) = try_parse_otpauth_uri(&input.secret)? {
            let final_name = if input.name.trim().is_empty() {
                parsed.name
            } else {
                input.name.trim().to_string()
            };
            let final_issuer = if input.issuer.trim().is_empty() {
                parsed.issuer
            } else {
                input.issuer.trim().to_string()
            };
            let final_account = if input.account_name.trim().is_empty() {
                parsed.account_name
            } else {
                input.account_name.trim().to_string()
            };
            (
                final_name,
                final_issuer,
                final_account,
                parsed.secret_base32,
                parsed.digits,
                parsed.period_secs,
                parsed.algorithm,
            )
        } else {
            let name = input.name.trim().to_string();
            if name.is_empty() {
                return Err(VericodeError::InvalidInput(
                    "TOTP account name must not be empty".to_string(),
                ));
            }
            let normalized = normalize_base32_secret(&input.secret)?;
            (
                name,
                input.issuer.trim().to_string(),
                input.account_name.trim().to_string(),
                normalized,
                validate_digits(input.digits)?,
                validate_period(input.period_secs)?,
                input.algorithm,
            )
        };

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    // Persist secret to OS credential store BEFORE writing SQLite metadata.
    secrets.set_secret(&secret_key(&id), &Redacted::new(normalized_secret))?;

    let insert_res = sqlx::query(
        r#"
        INSERT INTO totp_accounts (id, name, issuer, account_name, digits, period_secs, algorithm, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&name)
    .bind(&issuer)
    .bind(&account_name)
    .bind(i64::from(digits))
    .bind(i64::from(period_secs))
    .bind(algorithm.as_str())
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await;

    if let Err(err) = insert_res {
        let _ = secrets.delete_secret(&secret_key(&id));
        return Err(db_err(err));
    }

    get_totp_account(pool, secrets, &id).await
}

pub async fn update_totp_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    input: UpdateTotpAccountInput,
) -> VericodeResult<TotpAccount> {
    let existing = get_totp_account(pool, secrets, &input.id).await?;
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(VericodeError::InvalidInput(
            "TOTP account name must not be empty".to_string(),
        ));
    }
    let digits = validate_digits(input.digits)?;
    let period_secs = validate_period(input.period_secs)?;

    if let Some(raw_secret) = input.secret.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let normalized = if let Some(parsed) = try_parse_otpauth_uri(raw_secret)? {
            parsed.secret_base32
        } else {
            normalize_base32_secret(raw_secret)?
        };
        secrets.set_secret(&secret_key(&existing.id), &Redacted::new(normalized))?;
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE totp_accounts
        SET name = ?, issuer = ?, account_name = ?, digits = ?, period_secs = ?, algorithm = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&name)
    .bind(input.issuer.trim())
    .bind(input.account_name.trim())
    .bind(i64::from(digits))
    .bind(i64::from(period_secs))
    .bind(input.algorithm.as_str())
    .bind(&now)
    .bind(&existing.id)
    .execute(pool)
    .await
    .map_err(db_err)?;

    get_totp_account(pool, secrets, &existing.id).await
}

pub async fn delete_totp_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<()> {
    let res = sqlx::query("DELETE FROM totp_accounts WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;

    if res.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "TOTP account '{id}' not found"
        )));
    }

    secrets.delete_secret(&secret_key(id))?;
    Ok(())
}

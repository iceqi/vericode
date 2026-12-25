use crate::secrets::SecretStore;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;
use vericode_core::{
    CreateEmailAccountInput, EmailAccount, EmailProxyMode, EmailSecurityMode, EmailSyncStatus,
    Redacted, UpdateEmailAccountInput, VericodeError, VericodeResult,
};

#[derive(Debug, FromRow)]
struct EmailAccountRow {
    id: String,
    name: String,
    email_address: String,
    imap_host: String,
    imap_port: i64,
    security_mode: String,
    proxy_mode: String,
    proxy_host: Option<String>,
    proxy_port: Option<i64>,
    username: String,
    secret_ref: String,
    enabled: i64,
    listen_status: String,
    last_error: Option<String>,
    created_at: String,
    updated_at: String,
}

fn secret_key_for_email(account_id: &str) -> String {
    format!("email:{account_id}")
}

fn parse_utc(raw: &str) -> VericodeResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| VericodeError::Storage(format!("Corrupted UTC timestamp in database: {err}")))
}

fn row_to_account(row: EmailAccountRow, secrets: &dyn SecretStore) -> VericodeResult<EmailAccount> {
    let has_password = secrets.get_secret(&row.secret_ref)?.is_some();
    let imap_port = u16::try_from(row.imap_port)
        .map_err(|_| VericodeError::Storage("Invalid IMAP port in database".to_string()))?;
    let proxy_port = match row.proxy_port {
        Some(port) => Some(
            u16::try_from(port)
                .map_err(|_| VericodeError::Storage("Invalid proxy port in database".to_string()))?,
        ),
        None => None,
    };

    Ok(EmailAccount {
        id: row.id,
        name: row.name,
        email_address: row.email_address,
        imap_host: row.imap_host,
        imap_port,
        security_mode: EmailSecurityMode::from_db_str(&row.security_mode),
        proxy_mode: EmailProxyMode::from_db_str(&row.proxy_mode),
        proxy_host: row.proxy_host.filter(|s| !s.trim().is_empty()),
        proxy_port,
        username: row.username,
        has_password,
        enabled: row.enabled != 0,
        listen_status: EmailSyncStatus::from_db_str(&row.listen_status),
        last_error: row.last_error,
        created_at: parse_utc(&row.created_at)?,
        updated_at: parse_utc(&row.updated_at)?,
    })
}

fn validate_proxy_fields(
    proxy_mode: EmailProxyMode,
    proxy_host: Option<&str>,
    proxy_port: Option<u16>,
) -> VericodeResult<(Option<String>, Option<u16>)> {
    if proxy_mode == EmailProxyMode::None {
        return Ok((None, None));
    }

    let raw_host = proxy_host
        .map(str::trim)
        .unwrap_or_default()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_start_matches("socks5://")
        .trim_start_matches("socks5h://")
        .trim_end_matches('/');

    if raw_host.is_empty() || raw_host.contains(' ') || raw_host.contains('@') {
        return Err(VericodeError::InvalidInput(
            "Proxy host must be a valid hostname or IP without credentials".to_string(),
        ));
    }

    let port = proxy_port.filter(|&p| p > 0).ok_or_else(|| {
        VericodeError::InvalidInput("Proxy port must be between 1 and 65535".to_string())
    })?;

    Ok((Some(raw_host.to_string()), Some(port)))
}

fn validate_common_fields(
    name: &str,
    email_address: &str,
    imap_host: &str,
    imap_port: u16,
    username: &str,
) -> VericodeResult<(String, String, String, String)> {
    let name = name.trim().to_string();
    let email_address = email_address.trim().to_lowercase();
    let imap_host = imap_host.trim().to_string();
    let username = username.trim().to_string();

    if name.is_empty() {
        return Err(VericodeError::InvalidInput(
            "Mailbox name must not be empty".to_string(),
        ));
    }
    if email_address.is_empty() || !email_address.contains('@') || email_address.contains(' ') {
        return Err(VericodeError::InvalidInput(
            "Please provide a valid email address".to_string(),
        ));
    }
    if imap_host.is_empty() || imap_host.contains(' ') {
        return Err(VericodeError::InvalidInput(
            "IMAP server host must not be empty".to_string(),
        ));
    }
    if imap_port == 0 {
        return Err(VericodeError::InvalidInput(
            "IMAP port must be between 1 and 65535".to_string(),
        ));
    }
    if username.is_empty() {
        return Err(VericodeError::InvalidInput(
            "IMAP username must not be empty".to_string(),
        ));
    }

    Ok((name, email_address, imap_host, username))
}

fn map_sqlite_write_error(err: sqlx::Error, context: &str) -> VericodeError {
    if let sqlx::Error::Database(db_err) = &err {
        if db_err.is_unique_violation() {
            return VericodeError::Conflict(
                "An account with this email address already exists".to_string(),
            );
        }
    }
    VericodeError::Storage(format!("{context}: {err}"))
}

pub async fn list_email_accounts(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
) -> VericodeResult<Vec<EmailAccount>> {
    let rows: Vec<EmailAccountRow> = sqlx::query_as(
        r#"
        SELECT id, name, email_address, imap_host, imap_port, security_mode,
               proxy_mode, proxy_host, proxy_port,
               username, secret_ref, enabled, listen_status, last_error,
               created_at, updated_at
        FROM email_accounts
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to list email accounts: {err}")))?;

    rows.into_iter()
        .map(|row| row_to_account(row, secrets))
        .collect()
}

pub async fn get_email_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<EmailAccount> {
    let row: Option<EmailAccountRow> = sqlx::query_as(
        r#"
        SELECT id, name, email_address, imap_host, imap_port, security_mode,
               proxy_mode, proxy_host, proxy_port,
               username, secret_ref, enabled, listen_status, last_error,
               created_at, updated_at
        FROM email_accounts
        WHERE id = ?1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to fetch email account: {err}")))?;

    match row {
        Some(found) => row_to_account(found, secrets),
        None => Err(VericodeError::NotFound(format!(
            "Email account {id} not found"
        ))),
    }
}

pub async fn create_email_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    input: CreateEmailAccountInput,
) -> VericodeResult<EmailAccount> {
    let (name, email_address, imap_host, username) = validate_common_fields(
        &input.name,
        &input.email_address,
        &input.imap_host,
        input.imap_port,
        &input.username,
    )?;
    let (proxy_host, proxy_port) = validate_proxy_fields(
        input.proxy_mode,
        input.proxy_host.as_deref(),
        input.proxy_port,
    )?;

    if input.password.trim().is_empty() {
        return Err(VericodeError::InvalidInput(
            "Mailbox app password must not be empty".to_string(),
        ));
    }

    let id = Uuid::now_v7().to_string();
    let secret_ref = secret_key_for_email(&id);
    let now = Utc::now().to_rfc3339();
    let listen_status = if input.enabled {
        EmailSyncStatus::Idle
    } else {
        EmailSyncStatus::Disabled
    };

    // Persist secret in OS keychain first; roll it back if SQLite insert fails.
    let redacted_password = Redacted::new(input.password);
    secrets.set_secret(&secret_ref, &redacted_password)?;

    let insert_result = sqlx::query(
        r#"
        INSERT INTO email_accounts (
            id, name, email_address, imap_host, imap_port, security_mode,
            proxy_mode, proxy_host, proxy_port,
            username, secret_ref, enabled, listen_status, last_error,
            created_at, updated_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, NULL, ?14, ?14)
        "#,
    )
    .bind(&id)
    .bind(&name)
    .bind(&email_address)
    .bind(&imap_host)
    .bind(i64::from(input.imap_port))
    .bind(input.security_mode.as_str())
    .bind(input.proxy_mode.as_str())
    .bind(&proxy_host)
    .bind(proxy_port.map(i64::from))
    .bind(&username)
    .bind(&secret_ref)
    .bind(if input.enabled { 1_i64 } else { 0_i64 })
    .bind(listen_status.as_str())
    .bind(&now)
    .execute(pool)
    .await;

    if let Err(err) = insert_result {
        let _ = secrets.delete_secret(&secret_ref);
        return Err(map_sqlite_write_error(err, "Failed to create email account"));
    }

    get_email_account(pool, secrets, &id).await
}

pub async fn update_email_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    input: UpdateEmailAccountInput,
) -> VericodeResult<EmailAccount> {
    let (name, email_address, imap_host, username) = validate_common_fields(
        &input.name,
        &input.email_address,
        &input.imap_host,
        input.imap_port,
        &input.username,
    )?;
    let (proxy_host, proxy_port) = validate_proxy_fields(
        input.proxy_mode,
        input.proxy_host.as_deref(),
        input.proxy_port,
    )?;

    let existing: Option<(String,)> =
        sqlx::query_as("SELECT secret_ref FROM email_accounts WHERE id = ?1")
            .bind(&input.id)
            .fetch_optional(pool)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to lookup email account: {err}")))?;

    let Some((secret_ref,)) = existing else {
        return Err(VericodeError::NotFound(format!(
            "Email account {} not found",
            input.id
        )));
    };

    let now = Utc::now().to_rfc3339();
    let listen_status = if input.enabled {
        EmailSyncStatus::Idle
    } else {
        EmailSyncStatus::Disabled
    };

    sqlx::query(
        r#"
        UPDATE email_accounts
        SET name = ?1,
            email_address = ?2,
            imap_host = ?3,
            imap_port = ?4,
            security_mode = ?5,
            proxy_mode = ?6,
            proxy_host = ?7,
            proxy_port = ?8,
            username = ?9,
            enabled = ?10,
            listen_status = ?11,
            updated_at = ?12
        WHERE id = ?13
        "#,
    )
    .bind(&name)
    .bind(&email_address)
    .bind(&imap_host)
    .bind(i64::from(input.imap_port))
    .bind(input.security_mode.as_str())
    .bind(input.proxy_mode.as_str())
    .bind(&proxy_host)
    .bind(proxy_port.map(i64::from))
    .bind(&username)
    .bind(if input.enabled { 1_i64 } else { 0_i64 })
    .bind(listen_status.as_str())
    .bind(&now)
    .bind(&input.id)
    .execute(pool)
    .await
    .map_err(|err| map_sqlite_write_error(err, "Failed to update email account"))?;

    if let Some(password) = input.password {
        if !password.trim().is_empty() {
            let redacted = Redacted::new(password);
            secrets.set_secret(&secret_ref, &redacted)?;
        }
    }

    get_email_account(pool, secrets, &input.id).await
}

pub async fn set_email_account_enabled(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
    enabled: bool,
) -> VericodeResult<EmailAccount> {
    let now = Utc::now().to_rfc3339();
    let listen_status = if enabled {
        EmailSyncStatus::Idle
    } else {
        EmailSyncStatus::Disabled
    };

    let result = sqlx::query(
        r#"
        UPDATE email_accounts
        SET enabled = ?1,
            listen_status = ?2,
            updated_at = ?3
        WHERE id = ?4
        "#,
    )
    .bind(if enabled { 1_i64 } else { 0_i64 })
    .bind(listen_status.as_str())
    .bind(&now)
    .bind(id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to toggle email account: {err}")))?;

    if result.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "Email account {id} not found"
        )));
    }

    get_email_account(pool, secrets, id).await
}

pub async fn delete_email_account(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<()> {
    let existing: Option<(String,)> =
        sqlx::query_as("SELECT secret_ref FROM email_accounts WHERE id = ?1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to lookup email account: {err}")))?;

    let Some((secret_ref,)) = existing else {
        return Err(VericodeError::NotFound(format!(
            "Email account {id} not found"
        )));
    };

    sqlx::query("DELETE FROM email_accounts WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to delete email account: {err}")))?;

    secrets.delete_secret(&secret_ref)?;
    Ok(())
}

/// Updates runtime listener status and sanitized last error for a mailbox.
pub async fn update_email_listen_status(
    pool: &SqlitePool,
    id: &str,
    status: EmailSyncStatus,
    last_error: Option<&str>,
) -> VericodeResult<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE email_accounts
        SET listen_status = ?1,
            last_error = ?2,
            updated_at = ?3
        WHERE id = ?4
        "#,
    )
    .bind(status.as_str())
    .bind(last_error)
    .bind(&now)
    .bind(id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to update mailbox status: {err}")))?;
    Ok(())
}

/// Internal backend accessor for the IMAP listener (never expose over Tauri IPC).
pub async fn read_email_password(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<Redacted<String>> {
    let existing: Option<(String,)> =
        sqlx::query_as("SELECT secret_ref FROM email_accounts WHERE id = ?1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to lookup secret ref: {err}")))?;

    let Some((secret_ref,)) = existing else {
        return Err(VericodeError::NotFound(format!(
            "Email account {id} not found"
        )));
    };

    secrets.get_secret(&secret_ref)?.ok_or_else(|| {
        VericodeError::NotFound("Stored mailbox password not found in OS secret store".to_string())
    })
}

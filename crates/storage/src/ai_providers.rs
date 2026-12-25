use crate::secrets::SecretStore;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;
use vericode_core::{
    AiProvider, AiProviderKind, CreateAiProviderInput, Redacted, UpdateAiProviderInput,
    VericodeError, VericodeResult,
};

#[derive(Debug, FromRow)]
struct AiProviderRow {
    id: String,
    name: String,
    kind: String,
    base_url: String,
    secret_ref: Option<String>,
    model: String,
    timeout_secs: i64,
    max_retries: i64,
    enabled: i64,
    auto_learn: i64,
    auto_enable_rule: i64,
    created_at: String,
    updated_at: String,
}

fn secret_key_for_provider(id: &str) -> String {
    format!("ai:{id}")
}

fn parse_utc(raw: &str) -> VericodeResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| VericodeError::Storage(format!("Invalid AI provider UTC timestamp: {err}")))
}

fn validate_provider_fields(
    name: &str,
    base_url: &str,
    model: &str,
    timeout_secs: u32,
    max_retries: u32,
) -> VericodeResult<(String, String, String)> {
    let name = name.trim().to_string();
    let base_url = base_url.trim().trim_end_matches('/').to_string();
    let model = model.trim().to_string();

    if name.is_empty() {
        return Err(VericodeError::InvalidInput(
            "AI provider name must not be empty".to_string(),
        ));
    }
    if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
        return Err(VericodeError::InvalidInput(
            "AI Base URL must start with http:// or https://".to_string(),
        ));
    }
    if model.is_empty() {
        return Err(VericodeError::InvalidInput(
            "AI model name must not be empty".to_string(),
        ));
    }
    if !(5..=180).contains(&timeout_secs) {
        return Err(VericodeError::InvalidInput(
            "AI timeout must be between 5 and 180 seconds".to_string(),
        ));
    }
    if max_retries > 5 {
        return Err(VericodeError::InvalidInput(
            "AI max retries must be between 0 and 5".to_string(),
        ));
    }

    Ok((name, base_url, model))
}

fn row_to_provider(row: AiProviderRow, secrets: &dyn SecretStore) -> VericodeResult<AiProvider> {
    let has_api_key = match row.secret_ref.as_deref() {
        Some(secret_ref) => secrets.get_secret(secret_ref)?.is_some(),
        None => false,
    };

    Ok(AiProvider {
        id: row.id,
        name: row.name,
        kind: AiProviderKind::from_db_str(&row.kind),
        base_url: row.base_url,
        has_api_key,
        model: row.model,
        timeout_secs: u32::try_from(row.timeout_secs).unwrap_or(30),
        max_retries: u32::try_from(row.max_retries).unwrap_or(2),
        enabled: row.enabled != 0,
        auto_learn: row.auto_learn != 0,
        auto_enable_rule: row.auto_enable_rule != 0,
        created_at: parse_utc(&row.created_at)?,
        updated_at: parse_utc(&row.updated_at)?,
    })
}

pub async fn list_ai_providers(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
) -> VericodeResult<Vec<AiProvider>> {
    let rows: Vec<AiProviderRow> = sqlx::query_as(
        r#"
        SELECT id, name, kind, base_url, secret_ref, model, timeout_secs, max_retries,
               enabled, auto_learn, auto_enable_rule, created_at, updated_at
        FROM ai_providers
        ORDER BY enabled DESC, created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to list AI providers: {err}")))?;

    rows.into_iter()
        .map(|row| row_to_provider(row, secrets))
        .collect()
}

pub async fn get_ai_provider(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<AiProvider> {
    let row: Option<AiProviderRow> = sqlx::query_as(
        r#"
        SELECT id, name, kind, base_url, secret_ref, model, timeout_secs, max_retries,
               enabled, auto_learn, auto_enable_rule, created_at, updated_at
        FROM ai_providers
        WHERE id = ?1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to fetch AI provider: {err}")))?;

    match row {
        Some(found) => row_to_provider(found, secrets),
        None => Err(VericodeError::NotFound(format!(
            "AI provider {id} not found"
        ))),
    }
}

pub async fn get_active_auto_learn_provider(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
) -> VericodeResult<Option<AiProvider>> {
    let row: Option<AiProviderRow> = sqlx::query_as(
        r#"
        SELECT id, name, kind, base_url, secret_ref, model, timeout_secs, max_retries,
               enabled, auto_learn, auto_enable_rule, created_at, updated_at
        FROM ai_providers
        WHERE enabled = 1 AND auto_learn = 1
        ORDER BY updated_at DESC
        LIMIT 1
        "#,
    )
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to query active AI provider: {err}")))?;

    match row {
        Some(found) => Ok(Some(row_to_provider(found, secrets)?)),
        None => Ok(None),
    }
}

pub async fn create_ai_provider(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    input: CreateAiProviderInput,
) -> VericodeResult<AiProvider> {
    let (name, base_url, model) = validate_provider_fields(
        &input.name,
        &input.base_url,
        &input.model,
        input.timeout_secs,
        input.max_retries,
    )?;

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let api_key = input
        .api_key
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let secret_ref = if let Some(key) = api_key {
        let key_ref = secret_key_for_provider(&id);
        secrets.set_secret(&key_ref, &Redacted::new(key))?;
        Some(key_ref)
    } else {
        None
    };

    let insert = sqlx::query(
        r#"
        INSERT INTO ai_providers (
            id, name, kind, base_url, secret_ref, model, timeout_secs, max_retries,
            enabled, auto_learn, auto_enable_rule, created_at, updated_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)
        "#,
    )
    .bind(&id)
    .bind(&name)
    .bind(input.kind.as_str())
    .bind(&base_url)
    .bind(&secret_ref)
    .bind(&model)
    .bind(i64::from(input.timeout_secs))
    .bind(i64::from(input.max_retries))
    .bind(if input.enabled { 1_i64 } else { 0_i64 })
    .bind(if input.auto_learn { 1_i64 } else { 0_i64 })
    .bind(if input.auto_enable_rule { 1_i64 } else { 0_i64 })
    .bind(&now)
    .execute(pool)
    .await;

    if let Err(err) = insert {
        if let Some(ref key_ref) = secret_ref {
            let _ = secrets.delete_secret(key_ref);
        }
        return Err(VericodeError::Storage(format!(
            "Failed to create AI provider: {err}"
        )));
    }

    get_ai_provider(pool, secrets, &id).await
}

pub async fn update_ai_provider(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    input: UpdateAiProviderInput,
) -> VericodeResult<AiProvider> {
    let (name, base_url, model) = validate_provider_fields(
        &input.name,
        &input.base_url,
        &input.model,
        input.timeout_secs,
        input.max_retries,
    )?;

    let existing: Option<(Option<String>,)> =
        sqlx::query_as("SELECT secret_ref FROM ai_providers WHERE id = ?1")
            .bind(&input.id)
            .fetch_optional(pool)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to lookup AI provider: {err}")))?;

    let Some((mut secret_ref,)) = existing else {
        return Err(VericodeError::NotFound(format!(
            "AI provider {} not found",
            input.id
        )));
    };

    if let Some(raw_key) = input.api_key {
        let trimmed = raw_key.trim();
        if !trimmed.is_empty() {
            let key_ref = secret_ref
                .clone()
                .unwrap_or_else(|| secret_key_for_provider(&input.id));
            secrets.set_secret(&key_ref, &Redacted::new(trimmed.to_string()))?;
            secret_ref = Some(key_ref);
        }
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE ai_providers
        SET name = ?1,
            kind = ?2,
            base_url = ?3,
            secret_ref = ?4,
            model = ?5,
            timeout_secs = ?6,
            max_retries = ?7,
            enabled = ?8,
            auto_learn = ?9,
            auto_enable_rule = ?10,
            updated_at = ?11
        WHERE id = ?12
        "#,
    )
    .bind(&name)
    .bind(input.kind.as_str())
    .bind(&base_url)
    .bind(&secret_ref)
    .bind(&model)
    .bind(i64::from(input.timeout_secs))
    .bind(i64::from(input.max_retries))
    .bind(if input.enabled { 1_i64 } else { 0_i64 })
    .bind(if input.auto_learn { 1_i64 } else { 0_i64 })
    .bind(if input.auto_enable_rule { 1_i64 } else { 0_i64 })
    .bind(&now)
    .bind(&input.id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to update AI provider: {err}")))?;

    get_ai_provider(pool, secrets, &input.id).await
}

pub async fn delete_ai_provider(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<()> {
    let existing: Option<(Option<String>,)> =
        sqlx::query_as("SELECT secret_ref FROM ai_providers WHERE id = ?1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to lookup AI provider: {err}")))?;

    let Some((secret_ref,)) = existing else {
        return Err(VericodeError::NotFound(format!(
            "AI provider {id} not found"
        )));
    };

    sqlx::query("DELETE FROM ai_providers WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to delete AI provider: {err}")))?;

    if let Some(key_ref) = secret_ref {
        secrets.delete_secret(&key_ref)?;
    }

    Ok(())
}

/// Internal backend helper for reading stored API key from OS credential store.
pub async fn read_ai_api_key(
    pool: &SqlitePool,
    secrets: &dyn SecretStore,
    id: &str,
) -> VericodeResult<Option<Redacted<String>>> {
    let existing: Option<(Option<String>,)> =
        sqlx::query_as("SELECT secret_ref FROM ai_providers WHERE id = ?1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to lookup AI secret ref: {err}")))?;

    let Some((secret_ref,)) = existing else {
        return Err(VericodeError::NotFound(format!(
            "AI provider {id} not found"
        )));
    };

    match secret_ref {
        Some(key_ref) => secrets.get_secret(&key_ref),
        None => Ok(None),
    }
}

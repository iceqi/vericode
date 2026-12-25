use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;
use vericode_core::{
    AiLearningLogEntry, AiLearningStats, LocalParsingRule, ParsingRuleSummary, ParsingRuleVersion,
    RuleExtractConfig, RuleMatchCondition, RuleStatus, SaveParsingRuleInput, VericodeError,
    VericodeResult,
};

#[derive(Debug, FromRow)]
struct ParsingRuleJoinedRow {
    id: String,
    rule_name: String,
    source_label: String,
    sender_pattern: Option<String>,
    status: String,
    current_version: i64,
    hit_count: i64,
    fail_count: i64,
    learn_count: i64,
    last_hit_at: Option<String>,
    created_source: String,
    created_at: String,
    updated_at: String,
    match_json: String,
    extract_json: String,
    expires_minutes: Option<i64>,
    confidence: f64,
}

#[derive(Debug, FromRow)]
struct RuleVersionRow {
    id: String,
    rule_id: String,
    version: i64,
    match_json: String,
    extract_json: String,
    expires_minutes: Option<i64>,
    confidence: f64,
    created_source: String,
    created_at: String,
}

#[derive(Debug, FromRow)]
struct LearningLogRow {
    id: String,
    provider_id: Option<String>,
    rule_id: Option<String>,
    rule_version: Option<i64>,
    sender_summary: String,
    status: String,
    error_code: Option<String>,
    latency_ms: Option<i64>,
    created_at: String,
}

fn parse_utc(raw: &str) -> VericodeResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| VericodeError::Storage(format!("Invalid rule UTC timestamp: {err}")))
}

fn joined_row_to_summary(row: ParsingRuleJoinedRow) -> VericodeResult<ParsingRuleSummary> {
    let match_cond: RuleMatchCondition = serde_json::from_str(&row.match_json)
        .map_err(|err| VericodeError::Storage(format!("Corrupted rule match_json: {err}")))?;
    let extract: RuleExtractConfig = serde_json::from_str(&row.extract_json)
        .map_err(|err| VericodeError::Storage(format!("Corrupted rule extract_json: {err}")))?;

    let last_hit_at = match row.last_hit_at.as_deref() {
        Some(ts) => Some(parse_utc(ts)?),
        None => None,
    };

    Ok(ParsingRuleSummary {
        id: row.id,
        rule_name: row.rule_name,
        source_label: row.source_label,
        sender_pattern: row.sender_pattern,
        status: RuleStatus::from_db_str(&row.status),
        current_version: u32::try_from(row.current_version).unwrap_or(1),
        hit_count: u64::try_from(row.hit_count).unwrap_or(0),
        fail_count: u64::try_from(row.fail_count).unwrap_or(0),
        learn_count: u64::try_from(row.learn_count).unwrap_or(0),
        last_hit_at,
        created_source: row.created_source,
        created_at: parse_utc(&row.created_at)?,
        updated_at: parse_utc(&row.updated_at)?,
        match_cond,
        extract,
        expires_minutes: row.expires_minutes.and_then(|v| u32::try_from(v).ok()),
        confidence: row.confidence as f32,
    })
}

pub async fn list_parsing_rules(pool: &SqlitePool) -> VericodeResult<Vec<ParsingRuleSummary>> {
    let rows: Vec<ParsingRuleJoinedRow> = sqlx::query_as(
        r#"
        SELECT r.id, r.rule_name, r.source_label, r.sender_pattern, r.status,
               r.current_version, r.hit_count, r.fail_count, r.learn_count,
               r.last_hit_at, r.created_source, r.created_at, r.updated_at,
               v.match_json, v.extract_json, v.expires_minutes, v.confidence
        FROM parsing_rules r
        INNER JOIN parsing_rule_versions v
            ON v.rule_id = r.id AND v.version = r.current_version
        ORDER BY r.updated_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to list parsing rules: {err}")))?;

    rows.into_iter().map(joined_row_to_summary).collect()
}

pub async fn get_parsing_rule(pool: &SqlitePool, id: &str) -> VericodeResult<ParsingRuleSummary> {
    let row: Option<ParsingRuleJoinedRow> = sqlx::query_as(
        r#"
        SELECT r.id, r.rule_name, r.source_label, r.sender_pattern, r.status,
               r.current_version, r.hit_count, r.fail_count, r.learn_count,
               r.last_hit_at, r.created_source, r.created_at, r.updated_at,
               v.match_json, v.extract_json, v.expires_minutes, v.confidence
        FROM parsing_rules r
        INNER JOIN parsing_rule_versions v
            ON v.rule_id = r.id AND v.version = r.current_version
        WHERE r.id = ?1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to fetch parsing rule: {err}")))?;

    match row {
        Some(found) => joined_row_to_summary(found),
        None => Err(VericodeError::NotFound(format!(
            "Parsing rule {id} not found"
        ))),
    }
}

pub async fn list_enabled_local_rules(pool: &SqlitePool) -> VericodeResult<Vec<LocalParsingRule>> {
    let rows: Vec<ParsingRuleJoinedRow> = sqlx::query_as(
        r#"
        SELECT r.id, r.rule_name, r.source_label, r.sender_pattern, r.status,
               r.current_version, r.hit_count, r.fail_count, r.learn_count,
               r.last_hit_at, r.created_source, r.created_at, r.updated_at,
               v.match_json, v.extract_json, v.expires_minutes, v.confidence
        FROM parsing_rules r
        INNER JOIN parsing_rule_versions v
            ON v.rule_id = r.id AND v.version = r.current_version
        WHERE r.status = 'enabled'
        ORDER BY r.hit_count DESC, r.updated_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to load enabled rules: {err}")))?;

    let mut rules = Vec::with_capacity(rows.len());
    for row in rows {
        let summary = joined_row_to_summary(row)?;
        rules.push(LocalParsingRule {
            id: summary.id,
            rule_name: summary.rule_name,
            version: summary.current_version,
            match_cond: summary.match_cond,
            extract: summary.extract,
            expires_minutes: summary.expires_minutes,
            confidence: summary.confidence,
            enabled: true,
        });
    }
    Ok(rules)
}

/// Saves a new rule (v1) or appends a new immutable version to an existing rule.
/// Never overwrites historical versions, and preserves an already-enabled active version
/// if an AI re-learn produces a `PendingReview` draft.
pub async fn save_parsing_rule(
    pool: &SqlitePool,
    input: SaveParsingRuleInput,
) -> VericodeResult<ParsingRuleSummary> {
    let rule_name = input.rule_name.trim().to_string();
    let source_label = input.source_label.trim().to_string();
    if rule_name.is_empty() {
        return Err(VericodeError::InvalidInput(
            "Rule name must not be empty".to_string(),
        ));
    }
    if source_label.is_empty() {
        return Err(VericodeError::InvalidInput(
            "Source label must not be empty".to_string(),
        ));
    }
    if input.extract.pattern.trim().is_empty() {
        return Err(VericodeError::InvalidInput(
            "Extraction regex pattern must not be empty".to_string(),
        ));
    }

    let match_json = serde_json::to_string(&input.match_cond)
        .map_err(|err| VericodeError::Storage(format!("Failed to serialize match_cond: {err}")))?;
    let extract_json = serde_json::to_string(&input.extract)
        .map_err(|err| VericodeError::Storage(format!("Failed to serialize extract: {err}")))?;
    let now = Utc::now().to_rfc3339();
    let is_ai_source = input.created_source.eq_ignore_ascii_case("ai");

    let mut tx = pool
        .begin()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to start rule transaction: {err}")))?;

    // Check by explicit ID first, otherwise match by rule_name to version cleanly without collision.
    let existing: Option<(String, String, i64)> = if let Some(id) = input.id.as_deref() {
        sqlx::query_as("SELECT id, status, current_version FROM parsing_rules WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to lookup rule by id: {err}")))?
    } else {
        sqlx::query_as(
            "SELECT id, status, current_version FROM parsing_rules WHERE rule_name = ?1",
        )
        .bind(&rule_name)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to lookup rule by name: {err}")))?
    };

    let rule_id = if let Some((existing_id, existing_status, existing_current_version)) = existing {
        let (max_version,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(MAX(version), 0) FROM parsing_rule_versions WHERE rule_id = ?1",
        )
        .bind(&existing_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to read max rule version: {err}")))?;

        let next_version = max_version + 1;
        let version_id = Uuid::now_v7().to_string();

        sqlx::query(
            r#"
            INSERT INTO parsing_rule_versions (
                id, rule_id, version, match_json, extract_json,
                expires_minutes, confidence, created_source, created_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            "#,
        )
        .bind(&version_id)
        .bind(&existing_id)
        .bind(next_version)
        .bind(&match_json)
        .bind(&extract_json)
        .bind(input.expires_minutes.map(i64::from))
        .bind(f64::from(input.confidence.clamp(0.0, 1.0)))
        .bind(&input.created_source)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to insert rule version: {err}")))?;

        // Do not overwrite an active enabled rule with an unreviewed AI draft.
        let keep_previous_active = is_ai_source
            && existing_status == RuleStatus::Enabled.as_str()
            && input.status == RuleStatus::PendingReview;

        let effective_version = if keep_previous_active {
            existing_current_version
        } else {
            next_version
        };
        let effective_status = if keep_previous_active {
            existing_status
        } else {
            input.status.as_str().to_string()
        };

        sqlx::query(
            r#"
            UPDATE parsing_rules
            SET rule_name = ?1,
                source_label = ?2,
                sender_pattern = ?3,
                status = ?4,
                current_version = ?5,
                learn_count = learn_count + ?6,
                updated_at = ?7
            WHERE id = ?8
            "#,
        )
        .bind(&rule_name)
        .bind(&source_label)
        .bind(&input.match_cond.sender_pattern)
        .bind(&effective_status)
        .bind(effective_version)
        .bind(if is_ai_source { 1_i64 } else { 0_i64 })
        .bind(&now)
        .bind(&existing_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to update parsing rule: {err}")))?;

        existing_id
    } else {
        let new_id = Uuid::now_v7().to_string();
        let version_id = Uuid::now_v7().to_string();

        sqlx::query(
            r#"
            INSERT INTO parsing_rules (
                id, rule_name, source_label, sender_pattern, status, current_version,
                hit_count, fail_count, learn_count, last_hit_at, created_source,
                created_at, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, 1, 0, 0, ?6, NULL, ?7, ?8, ?8)
            "#,
        )
        .bind(&new_id)
        .bind(&rule_name)
        .bind(&source_label)
        .bind(&input.match_cond.sender_pattern)
        .bind(input.status.as_str())
        .bind(if is_ai_source { 1_i64 } else { 0_i64 })
        .bind(&input.created_source)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to insert parsing rule: {err}")))?;

        sqlx::query(
            r#"
            INSERT INTO parsing_rule_versions (
                id, rule_id, version, match_json, extract_json,
                expires_minutes, confidence, created_source, created_at
            )
            VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )
        .bind(&version_id)
        .bind(&new_id)
        .bind(&match_json)
        .bind(&extract_json)
        .bind(input.expires_minutes.map(i64::from))
        .bind(f64::from(input.confidence.clamp(0.0, 1.0)))
        .bind(&input.created_source)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|err| {
            VericodeError::Storage(format!("Failed to insert initial rule version: {err}"))
        })?;

        new_id
    };

    tx.commit()
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to commit rule transaction: {err}")))?;

    get_parsing_rule(pool, &rule_id).await
}

pub async fn set_parsing_rule_status(
    pool: &SqlitePool,
    id: &str,
    status: RuleStatus,
) -> VericodeResult<ParsingRuleSummary> {
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query("UPDATE parsing_rules SET status = ?1, updated_at = ?2 WHERE id = ?3")
        .bind(status.as_str())
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to update rule status: {err}")))?;

    if res.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "Parsing rule {id} not found"
        )));
    }

    get_parsing_rule(pool, id).await
}

pub async fn rollback_parsing_rule(
    pool: &SqlitePool,
    rule_id: &str,
    target_version: u32,
) -> VericodeResult<ParsingRuleSummary> {
    let version_row: Option<(String,)> = sqlx::query_as(
        "SELECT match_json FROM parsing_rule_versions WHERE rule_id = ?1 AND version = ?2",
    )
    .bind(rule_id)
    .bind(i64::from(target_version))
    .fetch_optional(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to lookup target rule version: {err}")))?;

    let Some((match_json,)) = version_row else {
        return Err(VericodeError::NotFound(format!(
            "Version {target_version} not found for rule {rule_id}"
        )));
    };

    let match_cond: RuleMatchCondition = serde_json::from_str(&match_json)
        .map_err(|err| VericodeError::Storage(format!("Corrupted rule match_json: {err}")))?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE parsing_rules
        SET current_version = ?1,
            sender_pattern = ?2,
            updated_at = ?3
        WHERE id = ?4
        "#,
    )
    .bind(i64::from(target_version))
    .bind(&match_cond.sender_pattern)
    .bind(&now)
    .bind(rule_id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to rollback rule version: {err}")))?;

    get_parsing_rule(pool, rule_id).await
}

pub async fn delete_parsing_rule(pool: &SqlitePool, id: &str) -> VericodeResult<()> {
    let res = sqlx::query("DELETE FROM parsing_rules WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to delete parsing rule: {err}")))?;

    if res.rows_affected() == 0 {
        return Err(VericodeError::NotFound(format!(
            "Parsing rule {id} not found"
        )));
    }
    Ok(())
}

pub async fn list_rule_versions(
    pool: &SqlitePool,
    rule_id: &str,
) -> VericodeResult<Vec<ParsingRuleVersion>> {
    let rows: Vec<RuleVersionRow> = sqlx::query_as(
        r#"
        SELECT id, rule_id, version, match_json, extract_json,
               expires_minutes, confidence, created_source, created_at
        FROM parsing_rule_versions
        WHERE rule_id = ?1
        ORDER BY version DESC
        "#,
    )
    .bind(rule_id)
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to list rule versions: {err}")))?;

    let mut versions = Vec::with_capacity(rows.len());
    for row in rows {
        let match_cond: RuleMatchCondition = serde_json::from_str(&row.match_json)
            .map_err(|err| VericodeError::Storage(format!("Corrupted match_json: {err}")))?;
        let extract: RuleExtractConfig = serde_json::from_str(&row.extract_json)
            .map_err(|err| VericodeError::Storage(format!("Corrupted extract_json: {err}")))?;
        versions.push(ParsingRuleVersion {
            id: row.id,
            rule_id: row.rule_id,
            version: u32::try_from(row.version).unwrap_or(1),
            match_cond,
            extract,
            expires_minutes: row.expires_minutes.and_then(|v| u32::try_from(v).ok()),
            confidence: row.confidence as f32,
            created_source: row.created_source,
            created_at: parse_utc(&row.created_at)?,
        });
    }
    Ok(versions)
}

pub async fn record_rule_hit(pool: &SqlitePool, rule_id: &str) -> VericodeResult<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE parsing_rules
        SET hit_count = hit_count + 1,
            last_hit_at = ?1,
            updated_at = ?1
        WHERE id = ?2
        "#,
    )
    .bind(&now)
    .bind(rule_id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to record rule hit: {err}")))?;
    Ok(())
}

pub async fn record_rule_fail(pool: &SqlitePool, rule_id: &str) -> VericodeResult<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE parsing_rules
        SET fail_count = fail_count + 1,
            updated_at = ?1
        WHERE id = ?2
        "#,
    )
    .bind(&now)
    .bind(rule_id)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to record rule fail: {err}")))?;
    Ok(())
}

pub async fn record_rule_test(
    pool: &SqlitePool,
    rule_id: &str,
    rule_version: u32,
    passed: bool,
    extracted_summary: Option<&str>,
    failure_reason: Option<&str>,
) -> VericodeResult<()> {
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO parsing_rule_tests (
            id, rule_id, rule_version, passed, extracted_summary, failure_reason, created_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        "#,
    )
    .bind(&id)
    .bind(rule_id)
    .bind(i64::from(rule_version))
    .bind(if passed { 1_i64 } else { 0_i64 })
    .bind(extracted_summary)
    .bind(failure_reason)
    .bind(&now)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to record rule test: {err}")))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn record_ai_learning_log(
    pool: &SqlitePool,
    provider_id: Option<&str>,
    rule_id: Option<&str>,
    rule_version: Option<u32>,
    sender_summary: &str,
    status: &str,
    error_code: Option<&str>,
    latency_ms: Option<i64>,
) -> VericodeResult<()> {
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO ai_learning_logs (
            id, provider_id, rule_id, rule_version, sender_summary,
            status, error_code, latency_ms, created_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        "#,
    )
    .bind(&id)
    .bind(provider_id)
    .bind(rule_id)
    .bind(rule_version.map(i64::from))
    .bind(sender_summary)
    .bind(status)
    .bind(error_code)
    .bind(latency_ms)
    .bind(&now)
    .execute(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to record AI learning log: {err}")))?;
    Ok(())
}

pub async fn list_ai_learning_logs(
    pool: &SqlitePool,
    limit: i64,
) -> VericodeResult<Vec<AiLearningLogEntry>> {
    let rows: Vec<LearningLogRow> = sqlx::query_as(
        r#"
        SELECT id, provider_id, rule_id, rule_version, sender_summary,
               status, error_code, latency_ms, created_at
        FROM ai_learning_logs
        ORDER BY created_at DESC
        LIMIT ?1
        "#,
    )
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to list AI learning logs: {err}")))?;

    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        entries.push(AiLearningLogEntry {
            id: row.id,
            provider_id: row.provider_id,
            rule_id: row.rule_id,
            rule_version: row.rule_version.and_then(|v| u32::try_from(v).ok()),
            sender_summary: row.sender_summary,
            status: row.status,
            error_code: row.error_code,
            latency_ms: row.latency_ms,
            created_at: parse_utc(&row.created_at)?,
        });
    }
    Ok(entries)
}

pub async fn get_ai_learning_stats(pool: &SqlitePool) -> VericodeResult<AiLearningStats> {
    let (total_ai_calls,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ai_learning_logs")
        .fetch_one(pool)
        .await
        .map_err(|err| VericodeError::Storage(format!("Failed to count AI calls: {err}")))?;

    let (rules_generated_success,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM ai_learning_logs WHERE status IN ('auto_enabled', 'pending_review')",
    )
    .fetch_one(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to count AI successes: {err}")))?;

    let (rules_validation_failed,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM ai_learning_logs WHERE status = 'validation_failed'",
    )
    .fetch_one(pool)
    .await
    .map_err(|err| VericodeError::Storage(format!("Failed to count AI validation failures: {err}")))?;

    let (local_rule_hits,): (i64,) =
        sqlx::query_as("SELECT COALESCE(SUM(hit_count), 0) FROM parsing_rules")
            .fetch_one(pool)
            .await
            .map_err(|err| VericodeError::Storage(format!("Failed to sum local rule hits: {err}")))?;

    let total_ai = u64::try_from(total_ai_calls).unwrap_or(0);
    let success = u64::try_from(rules_generated_success).unwrap_or(0);
    let validation_failed = u64::try_from(rules_validation_failed).unwrap_or(0);
    let local_hits = u64::try_from(local_rule_hits).unwrap_or(0);

    let ai_success_rate = if total_ai > 0 {
        (success as f64) / (total_ai as f64)
    } else {
        0.0
    };

    let total_resolutions = local_hits + total_ai;
    let local_hit_rate = if total_resolutions > 0 {
        (local_hits as f64) / (total_resolutions as f64)
    } else {
        0.0
    };

    Ok(AiLearningStats {
        total_ai_calls: total_ai,
        rules_generated_success: success,
        rules_validation_failed: validation_failed,
        local_rule_hits: local_hits,
        ai_fallback_calls: total_ai,
        ai_success_rate,
        local_hit_rate,
    })
}

use crate::rules::RuleRuntime;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
use vericode_ai_engine::{
    synthesize_parsing_rule, test_ai_connection, AiRequestConfig, ParsedAiRuleOutput,
};
use vericode_core::{
    AiConnectionTestInput, AiConnectionTestResult, AiProviderKind, LearnRuleOutcome,
    ModuleHealth, ModuleState, NormalizedEmail, Redacted, RuleStatus, RuleVerificationReport,
    SaveParsingRuleInput, VericodeError, VericodeResult,
};
use vericode_rule_engine::verify_rule_against_email;
use vericode_storage::StorageService;

#[derive(Debug, Default, Clone)]
pub struct AiRuntime {
    enabled_providers: Arc<AtomicUsize>,
}

impl AiRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_enabled_providers(&self, count: usize) {
        self.enabled_providers.store(count, Ordering::Relaxed);
    }

    pub fn health(&self) -> ModuleHealth {
        let count = self.enabled_providers.load(Ordering::Relaxed);
        ModuleHealth {
            module: "ai-engine".to_string(),
            state: if count > 0 {
                ModuleState::Ready
            } else {
                ModuleState::Idle
            },
            detail: Some(format!("{count} enabled providers")),
        }
    }

    pub async fn refresh_provider_count(&self, storage: &StorageService) {
        if let Ok(list) = storage.list_ai_providers().await {
            let enabled = list.iter().filter(|p| p.enabled).count();
            self.set_enabled_providers(enabled);
        }
    }

    pub async fn test_connection(
        &self,
        storage: &StorageService,
        input: AiConnectionTestInput,
    ) -> VericodeResult<AiConnectionTestResult> {
        let config = if let Some(provider_id) = input.provider_id.as_deref() {
            let provider = storage.get_ai_provider(provider_id).await?;
            let api_key = if let Some(raw) = input.api_key.filter(|k| !k.trim().is_empty()) {
                Some(Redacted::new(raw))
            } else {
                storage.read_ai_api_key(provider_id).await?
            };
            AiRequestConfig {
                kind: input.kind.unwrap_or(provider.kind),
                base_url: input.base_url.unwrap_or(provider.base_url),
                api_key,
                model: input.model.unwrap_or(provider.model),
                timeout_secs: input.timeout_secs.unwrap_or(provider.timeout_secs),
                max_retries: 0,
            }
        } else {
            let kind = input.kind.unwrap_or(AiProviderKind::OpenAiCompatible);
            let base_url = input
                .base_url
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VericodeError::InvalidInput("AI Base URL is required".to_string())
                })?;
            let model = input
                .model
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VericodeError::InvalidInput("AI model name is required".to_string())
                })?;
            let api_key = input
                .api_key
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(Redacted::new);
            AiRequestConfig {
                kind,
                base_url,
                api_key,
                model,
                timeout_secs: input.timeout_secs.unwrap_or(20),
                max_retries: 0,
            }
        };

        test_ai_connection(&config).await
    }

    /// Runs the AI rule-learning, local verification, persistence, and rule-cache refresh pipeline.
    /// Returns `Ok(None)` if no enabled auto-learn AI provider is configured.
    pub async fn try_learn_rule(
        &self,
        storage: &StorageService,
        rules: &RuleRuntime,
        email: &NormalizedEmail,
        candidate_hint: Option<&str>,
        default_ttl_minutes: u32,
    ) -> VericodeResult<Option<LearnRuleOutcome>> {
        let Some(provider) = storage.get_active_auto_learn_provider().await? else {
            return Ok(None);
        };

        let api_key = storage.read_ai_api_key(&provider.id).await?;
        let req_config = AiRequestConfig {
            kind: provider.kind,
            base_url: provider.base_url.clone(),
            api_key,
            model: provider.model.clone(),
            timeout_secs: provider.timeout_secs,
            max_retries: provider.max_retries,
        };

        let sender_summary = if email.sender_address.is_empty() {
            email.sender_display.clone()
        } else {
            email.sender_address.clone()
        };

        let started = Instant::now();
        let ai_result = synthesize_parsing_rule(&req_config, email, candidate_hint).await;
        let latency_ms = started.elapsed().as_millis() as i64;

        let parsed = match ai_result {
            Ok(out) => out,
            Err(err) => {
                let _ = storage
                    .record_ai_learning_log(
                        Some(&provider.id),
                        None,
                        None,
                        &sender_summary,
                        "error",
                        Some(err.code()),
                        Some(latency_ms),
                    )
                    .await;
                return Err(err);
            }
        };

        let draft = match parsed {
            ParsedAiRuleOutput::NoOtp => {
                let _ = storage
                    .record_ai_learning_log(
                        Some(&provider.id),
                        None,
                        None,
                        &sender_summary,
                        "no_otp",
                        None,
                        Some(latency_ms),
                    )
                    .await;
                return Ok(Some(LearnRuleOutcome {
                    rule: None,
                    verification: RuleVerificationReport {
                        passed: false,
                        extracted_code: None,
                        candidate_count: 0,
                        expires_minutes: None,
                        auto_enable_eligible: false,
                        issues: vec!["AI classified email as non-OTP".to_string()],
                    },
                    status: "no_otp".to_string(),
                    message: "AI determined this email does not contain a verification code"
                        .to_string(),
                }));
            }
            ParsedAiRuleOutput::Rule(rule) => rule,
        };

        let report = verify_rule_against_email(&draft, email, candidate_hint, default_ttl_minutes);

        if !report.passed {
            let reason = report.issues.join("; ");
            let _ = storage
                .record_ai_learning_log(
                    Some(&provider.id),
                    None,
                    None,
                    &sender_summary,
                    "validation_failed",
                    Some("VALIDATION_FAILED"),
                    Some(latency_ms),
                )
                .await;
            return Ok(Some(LearnRuleOutcome {
                rule: None,
                verification: report,
                status: "validation_failed".to_string(),
                message: format!("Generated rule rejected by local verification: {reason}"),
            }));
        }

        let target_status = if provider.auto_enable_rule && report.auto_enable_eligible {
            RuleStatus::Enabled
        } else {
            RuleStatus::PendingReview
        };

        let saved = storage
            .save_parsing_rule(SaveParsingRuleInput {
                id: None,
                rule_name: draft.rule_name,
                source_label: sender_summary.clone(),
                status: target_status,
                match_cond: draft.match_cond,
                extract: draft.extract,
                expires_minutes: report.expires_minutes.or(draft.expires_minutes),
                confidence: draft.confidence,
                created_source: "ai".to_string(),
            })
            .await?;

        let log_status = if target_status == RuleStatus::Enabled {
            "auto_enabled"
        } else {
            "pending_review"
        };

        let _ = storage
            .record_rule_test(
                &saved.id,
                saved.current_version,
                true,
                Some("matched"),
                None,
            )
            .await;

        let _ = storage
            .record_ai_learning_log(
                Some(&provider.id),
                Some(&saved.id),
                Some(saved.current_version),
                &sender_summary,
                log_status,
                None,
                Some(latency_ms),
            )
            .await;

        rules.reload_from_storage(storage).await;

        let message = if target_status == RuleStatus::Enabled {
            format!(
                "Learned and auto-enabled local rule '{}' (v{})",
                saved.rule_name, saved.current_version
            )
        } else {
            format!(
                "Learned rule '{}' (v{}) and queued for manual review",
                saved.rule_name, saved.current_version
            )
        };

        Ok(Some(LearnRuleOutcome {
            rule: Some(saved),
            verification: report,
            status: log_status.to_string(),
            message,
        }))
    }
}

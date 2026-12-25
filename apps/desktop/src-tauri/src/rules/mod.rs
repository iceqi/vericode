use std::sync::{Arc, RwLock};
use vericode_core::{LocalParsingRule, ModuleHealth, NormalizedEmail};
use vericode_rule_engine::{
    extract_heuristic_otp, has_otp_signal, RuleEngine, RuleExtractionResult,
};
use vericode_storage::StorageService;

#[derive(Debug, Default, Clone)]
pub struct RuleRuntime {
    engine: Arc<RwLock<RuleEngine>>,
}

impl RuleRuntime {
    pub fn new() -> Self {
        Self {
            engine: Arc::new(RwLock::new(RuleEngine::new())),
        }
    }

    pub fn set_rules(&self, rules: Vec<LocalParsingRule>) {
        if let Ok(mut guard) = self.engine.write() {
            guard.set_rules(rules);
        }
    }

    pub async fn reload_from_storage(&self, storage: &StorageService) {
        if let Ok(enabled_rules) = storage.list_enabled_local_rules().await {
            self.set_rules(enabled_rules);
        }
    }

    pub fn extract_saved_rules(
        &self,
        email: &NormalizedEmail,
        default_ttl_minutes: u32,
    ) -> Option<RuleExtractionResult> {
        let guard = self.engine.read().ok()?;
        guard.extract_saved_rules(email, default_ttl_minutes)
    }

    pub fn extract_heuristic(
        &self,
        email: &NormalizedEmail,
        default_ttl_minutes: u32,
    ) -> Option<RuleExtractionResult> {
        extract_heuristic_otp(email, default_ttl_minutes)
    }

    pub fn email_has_otp_signal(&self, email: &NormalizedEmail) -> bool {
        has_otp_signal(email)
    }

    pub fn extract(
        &self,
        email: &NormalizedEmail,
        default_ttl_minutes: u32,
    ) -> Option<RuleExtractionResult> {
        let guard = self.engine.read().ok()?;
        guard.extract(email, default_ttl_minutes)
    }

    pub fn health(&self) -> ModuleHealth {
        self.engine
            .read()
            .map(|g| g.health())
            .unwrap_or_else(|_| RuleEngine::new().health())
    }
}

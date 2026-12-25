pub mod imap_client;
pub mod parser;

pub use imap_client::{
    compute_uid_sync_plan, connect_and_login, next_backoff_secs, sync_folder_once,
    test_imap_connection, FolderSyncBatch, ImapConnectionParams, ImapSession, UidSyncPlan,
    DEFAULT_FOLDER, IDLE_RENEWAL_TIMEOUT, POLL_FALLBACK_INTERVAL,
};
pub use parser::{html_to_plain_text, normalize_body, parse_and_normalize_email};

use vericode_core::{ModuleHealth, ModuleState};

/// Coordinates multi-account IMAP IDLE listeners, polling fallbacks, and MIME normalization.
#[derive(Debug, Default)]
pub struct EmailEngine {
    active_accounts: usize,
}

impl EmailEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_active_accounts(&mut self, count: usize) {
        self.active_accounts = count;
    }

    pub fn active_accounts(&self) -> usize {
        self.active_accounts
    }

    pub fn health(&self) -> ModuleHealth {
        ModuleHealth {
            module: "email-engine".to_string(),
            state: if self.active_accounts > 0 {
                ModuleState::Ready
            } else {
                ModuleState::Idle
            },
            detail: Some(format!("{} active listeners", self.active_accounts)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_email_engine_is_idle() {
        let mut engine = EmailEngine::new();
        assert_eq!(engine.health().state, ModuleState::Idle);
        engine.set_active_accounts(2);
        assert_eq!(engine.health().state, ModuleState::Ready);
    }
}

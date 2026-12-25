use chrono::{DateTime, Utc};
use vericode_core::{
    AppSettings, CreateEmailAccountInput, EmailAccount, ModuleHealth, OtpRecord,
    UpdateAppSettingsInput, UpdateEmailAccountInput, VericodeResult,
};
use vericode_storage::StorageService;

#[derive(Debug, Clone)]
pub struct StorageRuntime {
    service: StorageService,
}

impl StorageRuntime {
    pub fn from_service(service: StorageService) -> Self {
        Self { service }
    }

    pub fn service(&self) -> StorageService {
        self.service.clone()
    }

    pub fn health(&self) -> ModuleHealth {
        self.service.health()
    }

    pub async fn get_app_settings(&self) -> VericodeResult<AppSettings> {
        self.service.get_app_settings().await
    }

    pub async fn update_app_settings(
        &self,
        input: UpdateAppSettingsInput,
    ) -> VericodeResult<AppSettings> {
        self.service.update_app_settings(input).await
    }

    pub async fn list_email_accounts(&self) -> VericodeResult<Vec<EmailAccount>> {
        self.service.list_email_accounts().await
    }

    pub async fn create_email_account(
        &self,
        input: CreateEmailAccountInput,
    ) -> VericodeResult<EmailAccount> {
        self.service.create_email_account(input).await
    }

    pub async fn update_email_account(
        &self,
        input: UpdateEmailAccountInput,
    ) -> VericodeResult<EmailAccount> {
        self.service.update_email_account(input).await
    }

    pub async fn set_email_account_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> VericodeResult<EmailAccount> {
        self.service.set_email_account_enabled(id, enabled).await
    }

    pub async fn delete_email_account(&self, id: &str) -> VericodeResult<()> {
        self.service.delete_email_account(id).await
    }

    pub async fn list_active_otp_records(&self, limit: i64) -> VericodeResult<Vec<OtpRecord>> {
        self.service.list_active_otp_records(limit).await
    }

    pub async fn mark_otp_copied(&self, id: &str) -> VericodeResult<()> {
        self.service.mark_otp_copied(id).await
    }

    pub async fn delete_expired_otp_records(&self, now: DateTime<Utc>) -> VericodeResult<u64> {
        self.service.delete_expired_otp_records(now).await
    }
}

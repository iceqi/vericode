use vericode_core::{ModuleHealth, PairingSessionInfo, VericodeResult};
use vericode_device_manager::DeviceManager;
use vericode_storage::StorageService;

#[derive(Debug, Default, Clone)]
pub struct DeviceRuntime {
    manager: DeviceManager,
}

impl DeviceRuntime {
    pub fn new() -> Self {
        Self {
            manager: DeviceManager::new(),
        }
    }

    pub fn manager(&self) -> DeviceManager {
        self.manager.clone()
    }

    pub async fn refresh_paired_count(&self, storage: &StorageService) {
        if let Ok(list) = storage.list_devices().await {
            self.manager.set_paired_count(list.len());
        }
    }

    pub fn start_pairing_session(
        &self,
        node_name: String,
        ip_addresses: Vec<String>,
        port: u16,
        cert_fingerprint: String,
    ) -> VericodeResult<PairingSessionInfo> {
        self.manager
            .start_pairing_session(node_name, ip_addresses, port, cert_fingerprint)
    }

    pub fn cancel_pairing_session(&self) {
        self.manager.cancel_pairing_session();
    }

    pub fn health(&self) -> ModuleHealth {
        self.manager.health()
    }
}

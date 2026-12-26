pub mod ai;
pub mod commands;
pub mod device;
pub mod email;
pub mod network;
pub mod notification;
pub mod rules;
pub mod services;
pub mod storage;

use notification::{
    configure_overlay_windows, init_notch_detection, setup_system_tray, MAIN_WINDOW_LABEL,
};
use services::AppState;
use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tracing_subscriber::EnvFilter;
use vericode_storage::StorageService;

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .on_window_event(|window, event| {
            // Keep Vericode running in the system tray when closing the main window.
            if window.label() == MAIN_WINDOW_LABEL {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            // Detect hardware notch and harden overlay windows on the main UI thread at startup.
            init_notch_detection();
            configure_overlay_windows(app);

            let data_dir = app.path().app_data_dir()?;
            let storage = tauri::async_runtime::block_on(StorageService::connect(&data_dir))
                .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
            let state = AppState::from_storage(storage);
            state.attach_app_handle(app.handle().clone());
            state.start_background_services();
            app.manage(state);

            if let Err(err) = setup_system_tray(app) {
                tracing::warn!(error = %err, "Failed to initialize system tray icon");
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_bootstrap,
            commands::ping_backend,
            commands::get_app_settings,
            commands::update_app_settings,
            commands::list_email_accounts,
            commands::create_email_account,
            commands::update_email_account,
            commands::set_email_account_enabled,
            commands::delete_email_account,
            commands::test_email_connection,
            commands::sync_email_account_now,
            commands::list_otp_records,
            commands::mark_otp_copied,
            commands::copy_otp_code,
            commands::delete_otp_record,
            commands::cleanup_expired_otps,
            commands::get_notch_otp,
            commands::hide_notch_hud,
            commands::preview_notch_hud,
            commands::get_popup_otp,
            commands::hide_otp_popup,
            commands::preview_otp_popup,
            commands::play_notification_sound,
            commands::open_main_window,
            commands::open_repository_url,
            commands::list_ai_providers,
            commands::create_ai_provider,
            commands::update_ai_provider,
            commands::delete_ai_provider,
            commands::test_ai_connection,
            commands::get_ai_learning_stats,
            commands::list_ai_learning_logs,
            commands::list_parsing_rules,
            commands::save_parsing_rule,
            commands::set_parsing_rule_status,
            commands::delete_parsing_rule,
            commands::list_rule_versions,
            commands::rollback_parsing_rule,
            commands::test_parsing_rule,
            commands::learn_rule_from_sample,
            commands::get_lan_server_status,
            commands::list_network_interfaces,
            commands::restart_lan_server,
            commands::start_device_pairing,
            commands::cancel_device_pairing,
            commands::list_paired_devices,
            commands::set_device_allow_receive,
            commands::revoke_device,
            commands::list_totp_accounts,
            commands::create_totp_account,
            commands::update_totp_account,
            commands::delete_totp_account,
            commands::copy_totp_code,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Vericode desktop application");
}

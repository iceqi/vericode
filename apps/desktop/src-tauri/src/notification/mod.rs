use chrono::Utc;
use std::sync::{Arc, OnceLock, RwLock};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager};
use tauri_plugin_notification::NotificationExt;
use vericode_core::{AppSettings, ModuleHealth, ModuleState, OtpRecord, OtpSourceType};

pub const NOTCH_WINDOW_LABEL: &str = "notch-hud";
pub const POPUP_WINDOW_LABEL: &str = "otp-popup";
pub const MAIN_WINDOW_LABEL: &str = "main";
pub const NOTCH_HUD_WIDTH: f64 = 388.0;
pub const NOTCH_HUD_HEIGHT: f64 = 96.0;
pub const POPUP_WIDTH: f64 = 360.0;
pub const POPUP_HEIGHT: f64 = 152.0;

pub const EVENT_OTP_RECEIVED: &str = "otp:received";
pub const EVENT_OTP_UPDATED: &str = "otp:updated";
pub const EVENT_OTP_EXPIRED: &str = "otp:expired";
pub const EVENT_NOTCH_SHOW: &str = "notch:show";
pub const EVENT_NOTCH_HIDE: &str = "notch:hide";
pub const EVENT_POPUP_SHOW: &str = "popup:show";
pub const EVENT_POPUP_HIDE: &str = "popup:hide";

/// Desktop system notification, system tray, floating OTP popup, sound chime,
/// and macOS hardware-notch HUD runtime coordinator.
#[derive(Clone, Default)]
pub struct NotificationRuntime {
    app_handle: Arc<RwLock<Option<AppHandle>>>,
    current_notch_otp: Arc<RwLock<Option<OtpRecord>>>,
    current_popup_otp: Arc<RwLock<Option<OtpRecord>>>,
}

impl std::fmt::Debug for NotificationRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let attached = self
            .app_handle
            .read()
            .map(|g| g.is_some())
            .unwrap_or(false);
        f.debug_struct("NotificationRuntime")
            .field("attached", &attached)
            .finish()
    }
}

impl NotificationRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn attach(&self, app: AppHandle) {
        if let Ok(mut guard) = self.app_handle.write() {
            *guard = Some(app);
        }
    }

    fn handle(&self) -> Option<AppHandle> {
        self.app_handle.read().ok().and_then(|g| g.clone())
    }

    pub fn health(&self) -> ModuleHealth {
        let detail = if primary_display_has_notch() {
            "tray + notification + popup + sound + notch HUD ready"
        } else {
            "tray + notification + popup + sound ready (no hardware notch)"
        };
        ModuleHealth {
            module: "notification".to_string(),
            state: ModuleState::Ready,
            detail: Some(detail.to_string()),
        }
    }

    pub fn current_notch_otp(&self) -> Option<OtpRecord> {
        let guard = self.current_notch_otp.read().ok()?;
        let otp = guard.as_ref()?;
        if otp.expires_at <= Utc::now() {
            return None;
        }
        Some(otp.clone())
    }

    pub fn current_popup_otp(&self) -> Option<OtpRecord> {
        let guard = self.current_popup_otp.read().ok()?;
        let otp = guard.as_ref()?;
        if otp.expires_at <= Utc::now() {
            return None;
        }
        Some(otp.clone())
    }

    /// Dispatches a newly arrived verification code to frontend listeners, OS notification,
    /// notification sound chime, desktop floating popup window, and (only when a macOS
    /// hardware notch is present) the top-center Notch HUD capsule.
    pub fn dispatch_new_otp(&self, otp: &OtpRecord, settings: &AppSettings) {
        let Some(app) = self.handle() else {
            return;
        };

        let _ = app.emit(EVENT_OTP_RECEIVED, otp);

        if settings.sound_enabled {
            play_notification_sound();
        }

        if settings.notifications_enabled {
            let source_tag = match otp.source_type {
                OtpSourceType::Email => "邮件",
                OtpSourceType::Sms => "短信",
            };
            let title = format!("{} · {}", otp.source_name, source_tag);
            let remaining_mins = (otp.expires_at - Utc::now()).num_minutes().max(1);
            let body = format!("验证码 {}（约 {} 分钟内有效）", otp.code, remaining_mins);
            if let Err(err) = app.notification().builder().title(title).body(body).show() {
                tracing::warn!(error = %err, "Failed to dispatch desktop notification");
            }
        }

        if settings.popup_enabled {
            self.show_otp_popup(otp.clone());
        }

        // Only display inside the macOS notch when the primary display physically has a notch.
        if settings.notch_hud_enabled && primary_display_has_notch() {
            self.show_notch_hud(otp.clone());
        }
    }

    pub fn emit_otp_updated(&self) {
        if let Some(app) = self.handle() {
            let _ = app.emit(EVENT_OTP_UPDATED, ());
        }
    }

    pub fn handle_expired_cleanup(&self, deleted_count: u64) {
        let now = Utc::now();
        let should_hide_notch = self
            .current_notch_otp
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|otp| otp.expires_at <= now))
            .unwrap_or(false);
        if should_hide_notch {
            self.hide_notch_hud();
        }

        let should_hide_popup = self
            .current_popup_otp
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|otp| otp.expires_at <= now))
            .unwrap_or(false);
        if should_hide_popup {
            self.hide_otp_popup();
        }

        if deleted_count > 0 {
            if let Some(app) = self.handle() {
                let _ = app.emit(EVENT_OTP_EXPIRED, deleted_count);
            }
        }
    }

    /// Shows the frameless transparent Notch HUD centered at the top edge of the primary display.
    /// Dispatches onto the main UI thread and uses non-activating ordering so it never steals focus
    /// or blocks desktop clicks.
    pub fn show_notch_hud(&self, otp: OtpRecord) {
        if !primary_display_has_notch() {
            return;
        }

        if let Ok(mut guard) = self.current_notch_otp.write() {
            *guard = Some(otp.clone());
        }

        let Some(app) = self.handle() else {
            return;
        };

        let app_clone = app.clone();
        let otp_clone = otp;
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = app_clone.get_webview_window(NOTCH_WINDOW_LABEL) {
                position_notch_window(&window);
                show_overlay_non_activating(&window, true);
                let _ = app_clone.emit_to(NOTCH_WINDOW_LABEL, EVENT_NOTCH_SHOW, &otp_clone);
            }
        });
    }

    /// Hides the Notch HUD cleanly and restores cursor pass-through on the main UI thread.
    pub fn hide_notch_hud(&self) {
        if let Ok(mut guard) = self.current_notch_otp.write() {
            *guard = None;
        }
        if let Some(app) = self.handle() {
            let app_clone = app.clone();
            let _ = app.run_on_main_thread(move || {
                let _ = app_clone.emit_to(NOTCH_WINDOW_LABEL, EVENT_NOTCH_HIDE, ());
                if let Some(window) = app_clone.get_webview_window(NOTCH_WINDOW_LABEL) {
                    hide_overlay_window(&window);
                }
            });
        }
    }

    /// Shows the frameless floating OTP popup card in the corner of the primary display.
    /// Dispatches onto the main UI thread and uses non-activating ordering so it never steals focus
    /// or blocks clicks elsewhere on the desktop.
    pub fn show_otp_popup(&self, otp: OtpRecord) {
        if let Ok(mut guard) = self.current_popup_otp.write() {
            *guard = Some(otp.clone());
        }

        let Some(app) = self.handle() else {
            return;
        };

        let app_clone = app.clone();
        let otp_clone = otp;
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = app_clone.get_webview_window(POPUP_WINDOW_LABEL) {
                position_popup_window(&window);
                show_overlay_non_activating(&window, false);
                let _ = app_clone.emit_to(POPUP_WINDOW_LABEL, EVENT_POPUP_SHOW, &otp_clone);
            }
        });
    }

    /// Hides the floating OTP popup card cleanly and restores cursor pass-through on the main UI thread.
    pub fn hide_otp_popup(&self) {
        if let Ok(mut guard) = self.current_popup_otp.write() {
            *guard = None;
        }
        if let Some(app) = self.handle() {
            let app_clone = app.clone();
            let _ = app.run_on_main_thread(move || {
                let _ = app_clone.emit_to(POPUP_WINDOW_LABEL, EVENT_POPUP_HIDE, ());
                if let Some(window) = app_clone.get_webview_window(POPUP_WINDOW_LABEL) {
                    hide_overlay_window(&window);
                }
            });
        }
    }

    pub fn hide_overlays_if_matches(&self, otp_id: &str) {
        let notch_matches = self
            .current_notch_otp
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|o| o.id == otp_id))
            .unwrap_or(false);
        if notch_matches {
            self.hide_notch_hud();
        }

        let popup_matches = self
            .current_popup_otp
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|o| o.id == otp_id))
            .unwrap_or(false);
        if popup_matches {
            self.hide_otp_popup();
        }
    }

    pub fn show_main_window(&self) {
        if let Some(app) = self.handle() {
            let app_clone = app.clone();
            let _ = app.run_on_main_thread(move || {
                show_main_window(&app_clone);
            });
        }
    }
}

static HAS_NOTCH_CACHE: OnceLock<bool> = OnceLock::new();

/// Caches hardware notch detection on the main UI thread at startup so background
/// Tokio workers never call AppKit `NSScreen` APIs off the main thread.
pub fn init_notch_detection() {
    let _ = HAS_NOTCH_CACHE.get_or_init(detect_primary_display_has_notch);
}

/// Hardens the floating overlay windows (`notch-hud` and `otp-popup`) on startup:
/// non-focusable, hidden, and cursor-transparent while hidden so they can never
/// intercept or block clicks anywhere on the desktop.
pub fn configure_overlay_windows(app: &tauri::App) {
    for label in [NOTCH_WINDOW_LABEL, POPUP_WINDOW_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_focusable(false);
            let _ = window.set_ignore_cursor_events(true);
            let _ = window.hide();
        }
    }
}

/// Shows an overlay window without stealing key focus or activating the app.
fn show_overlay_non_activating(window: &tauri::WebviewWindow, is_notch: bool) {
    let _ = window.set_focusable(false);
    let _ = window.set_ignore_cursor_events(false);

    #[cfg(target_os = "macos")]
    {
        if let Ok(ns_window) = window.ns_window() {
            macos_order_front_non_activating(ns_window, is_notch);
            return;
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = is_notch;
        let _ = window.set_visible_on_all_workspaces(true);
    }

    let _ = window.show();
}

/// Hides an overlay window and enables cursor pass-through as an extra safeguard.
fn hide_overlay_window(window: &tauri::WebviewWindow) {
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.hide();
}

#[cfg(target_os = "macos")]
fn macos_order_front_non_activating(ns_window: *mut std::ffi::c_void, is_notch: bool) {
    use std::ffi::{c_char, c_void};

    if ns_window.is_null() {
        return;
    }

    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    // NSWindowCollectionBehavior: CanJoinAllSpaces (1<<0) | Stationary (1<<4)
    // | IgnoresCycle (1<<6) | FullScreenAuxiliary (1<<8)
    const COLLECTION_BEHAVIOR: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
    // NSStatusWindowLevel = 25 (menu bar / notch), NSFloatingWindowLevel = 3 (corner popup)
    let window_level: isize = if is_notch { 25 } else { 3 };

    unsafe {
        let send_usize: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_isize: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, bool) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());

        send_usize(
            ns_window,
            sel_registerName(c"setCollectionBehavior:".as_ptr()),
            COLLECTION_BEHAVIOR,
        );
        send_isize(
            ns_window,
            sel_registerName(c"setLevel:".as_ptr()),
            window_level,
        );
        send_bool(
            ns_window,
            sel_registerName(c"setHidesOnDeactivate:".as_ptr()),
            false,
        );
        // Order window front without making it key or activating the application.
        send_void(
            ns_window,
            sel_registerName(c"orderFrontRegardless".as_ptr()),
        );
    }
}

/// Detects dynamically whether the primary display has a macOS hardware notch (camera housing).
/// Uses AppKit `NSScreen.screens.firstObject.safeAreaInsets.top > 0.0` on macOS 12+;
/// always returns `false` on Macs without a notch and on Windows/Linux.
pub fn primary_display_has_notch() -> bool {
    *HAS_NOTCH_CACHE.get_or_init(detect_primary_display_has_notch)
}

fn detect_primary_display_has_notch() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos_primary_screen_has_notch()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
fn macos_primary_screen_has_notch() -> bool {
    use std::ffi::{c_char, c_void};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSEdgeInsets {
        top: f64,
        left: f64,
        bottom: f64,
        right: f64,
    }

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_stret();
    }

    unsafe {
        let ns_screen_cls = objc_getClass(c"NSScreen".as_ptr());
        if ns_screen_cls.is_null() {
            return false;
        }

        let send_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());

        let screens_sel = sel_registerName(c"screens".as_ptr());
        let screens = send_ptr(ns_screen_cls, screens_sel);
        if screens.is_null() {
            return false;
        }

        let first_sel = sel_registerName(c"firstObject".as_ptr());
        let primary_screen = send_ptr(screens, first_sel);
        if primary_screen.is_null() {
            return false;
        }

        let safe_area_sel = sel_registerName(c"safeAreaInsets".as_ptr());
        let responds_sel = sel_registerName(c"respondsToSelector:".as_ptr());
        let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool =
            std::mem::transmute(objc_msgSend as *const ());
        if !send_responds(primary_screen, responds_sel, safe_area_sel) {
            return false;
        }

        #[cfg(target_arch = "aarch64")]
        let insets: NSEdgeInsets = {
            let send_insets: unsafe extern "C" fn(*mut c_void, *mut c_void) -> NSEdgeInsets =
                std::mem::transmute(objc_msgSend as *const ());
            send_insets(primary_screen, safe_area_sel)
        };

        #[cfg(target_arch = "x86_64")]
        let insets: NSEdgeInsets = {
            let mut out = NSEdgeInsets {
                top: 0.0,
                left: 0.0,
                bottom: 0.0,
                right: 0.0,
            };
            let send_insets_stret: unsafe extern "C" fn(
                *mut NSEdgeInsets,
                *mut c_void,
                *mut c_void,
            ) = std::mem::transmute(objc_msgSend_stret as *const ());
            send_insets_stret(&mut out, primary_screen, safe_area_sel);
            out
        };

        insets.top > 0.0
    }
}

const BUBBLE_CHIME_WAV: &[u8] = include_bytes!("../../assets/bubble_chime.wav");

/// Materializes the embedded dual-bubble WAV chime once in the OS temp dir for instant playback.
fn ensure_bubble_chime_path() -> Option<std::path::PathBuf> {
    let path = std::env::temp_dir().join("vericode_bubble_chime_v1.wav");
    if path.exists() {
        return Some(path);
    }
    std::fs::write(&path, BUBBLE_CHIME_WAV).ok()?;
    Some(path)
}

/// Plays a crisp non-blocking dual-bubble notification chime when a new OTP arrives.
/// Works reliably even when the main desktop window is hidden in the system tray.
pub fn play_notification_sound() {
    let chime_path = ensure_bubble_chime_path();

    #[cfg(target_os = "macos")]
    {
        if let Some(ref path) = chime_path {
            if std::process::Command::new("/usr/bin/afplay")
                .arg(path)
                .spawn()
                .is_ok()
            {
                return;
            }
        }
        for fallback in [
            "/System/Library/Sounds/Pop.aiff",
            "/System/Library/Sounds/Tink.aiff",
        ] {
            if std::path::Path::new(fallback).exists() {
                let _ = std::process::Command::new("/usr/bin/afplay")
                    .arg(fallback)
                    .spawn();
                return;
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = if let Some(ref path) = chime_path {
            let escaped = path.to_string_lossy().replace('\'', "''");
            format!("(New-Object Media.SoundPlayer '{escaped}').PlaySync()")
        } else {
            "[System.Media.SystemSounds]::Asterisk.Play()".to_string()
        };
        let _ = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(ref path) = chime_path {
            if std::process::Command::new("paplay").arg(path).spawn().is_ok() {
                return;
            }
            if std::process::Command::new("aplay")
                .args(["-q"])
                .arg(path)
                .spawn()
                .is_ok()
            {
                return;
            }
        }
        let _ = std::process::Command::new("canberra-gtk-play")
            .args(["-i", "message-new-instant"])
            .spawn();
    }
}

pub fn position_notch_window(window: &tauri::WebviewWindow) {
    let _ = window.set_size(LogicalSize::new(NOTCH_HUD_WIDTH, NOTCH_HUD_HEIGHT));
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let scale = monitor.scale_factor();
        let logical_width = (monitor.size().width as f64) / scale;
        let origin_x = (monitor.position().x as f64) / scale;
        let origin_y = (monitor.position().y as f64) / scale;
        let x = origin_x + ((logical_width - NOTCH_HUD_WIDTH) / 2.0).max(0.0);
        let _ = window.set_position(LogicalPosition::new(x, origin_y));
    }
}

pub fn position_popup_window(window: &tauri::WebviewWindow) {
    let _ = window.set_size(LogicalSize::new(POPUP_WIDTH, POPUP_HEIGHT));
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let scale = monitor.scale_factor();
        let work = monitor.work_area();
        let work_x = (work.position.x as f64) / scale;
        let work_y = (work.position.y as f64) / scale;
        let work_w = (work.size.width as f64) / scale;

        let margin = 16.0;
        let x = work_x + (work_w - POPUP_WIDTH - margin).max(0.0);
        #[cfg(target_os = "macos")]
        let y = work_y + margin;
        #[cfg(not(target_os = "macos"))]
        let y = {
            let work_h = (work.size.height as f64) / scale;
            work_y + (work_h - POPUP_HEIGHT - margin).max(0.0)
        };

        let _ = window.set_position(LogicalPosition::new(x, y));
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Initializes the desktop system tray icon and menu for background operation.
pub fn setup_system_tray(app: &tauri::App) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "open", "打开 Vericode", true, None::<&str>)?;
    let hide_overlays_item = MenuItem::with_id(
        app,
        "hide_overlays",
        "隐藏提示浮窗",
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 Vericode", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &hide_overlays_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("vericode-tray")
        .menu(&menu)
        .tooltip("Vericode · 本地验证码助手")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "hide_overlays" => {
                if let Some(window) = app.get_webview_window(NOTCH_WINDOW_LABEL) {
                    hide_overlay_window(&window);
                }
                if let Some(window) = app.get_webview_window(POPUP_WINDOW_LABEL) {
                    hide_overlay_window(&window);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

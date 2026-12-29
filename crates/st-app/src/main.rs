#![cfg_attr(windows, windows_subsystem = "windows")]

mod crash;

use gpui::*;
use st_ipc::{IpcCommand, send_ipc_command};
use st_ui::{AppState, FluentAssets, SpeechTranslateApp, state::SettingsSection, state::UiEvent};
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

fn prune_old_logs(logs_dir: &std::path::Path, retention_days: u32) {
    let cutoff = std::time::SystemTime::now()
        .checked_sub(Duration::from_secs(retention_days.max(1) as u64 * 86_400));
    let Some(cutoff) = cutoff else { return };
    if let Ok(entries) = std::fs::read_dir(logs_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("log") {
                if let Ok(meta) = p.metadata() {
                    if let Ok(modified) = meta.modified() {
                        if modified < cutoff {
                            let _ = std::fs::remove_file(&p);
                        }
                    }
                }
            }
        }
    }
}

fn main() -> anyhow::Result<()> {
    if crash::show_if_requested() {
        return Ok(());
    }
    #[cfg(windows)]
    st_ui::platform::accept_elevation()?;
    crash::install();
    let boot = st_core::AppPaths::resolve(None, None);
    let startup_cfg = st_core::AppConfig::load_or_create(&boot.config_file());
    let logs_dir = startup_cfg.paths().logs_dir;
    crash::set_log_directory(logs_dir.clone());
    let level_str = startup_cfg.logging.log_level.to_lowercase();
    let filter_spec = if startup_cfg.logging.suppress_third_party {
        format!(
            "warn,speech_translate={level_str},st_core={level_str},st_audio={level_str},st_asr={level_str},st_models={level_str},st_translate={level_str},st_tts={level_str},st_ui={level_str},st_ipc={level_str},st_hotkeys={level_str}"
        )
    } else {
        level_str
    };
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(filter_spec));

    use tracing_subscriber::fmt::writer::MakeWriterExt;
    if startup_cfg.logging.write_to_disk {
        let _ = std::fs::create_dir_all(&logs_dir);
        prune_old_logs(&logs_dir, startup_cfg.logging.rotation_days);
        let log_file_path = logs_dir.join(format!(
            "speech-translate-{}.log",
            chrono::Local::now().format("%Y-%m-%d")
        ));
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_file_path)
        {
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file).and(std::io::stderr))
                .init();
        } else {
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_writer(std::io::stderr)
                .init();
            tracing::warn!("Could not open log file. Using standard error.");
        }
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_writer(std::io::stderr)
            .init();
    }

    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("st-async-worker")
        .build()?;

    // Fast single-instance check BEFORE heavy init (audio/GPU/SQLite):
    // if an instance is already listening on our IPC socket, ask it to show/focus its Main Window and exit immediately!
    let sock_name = startup_cfg.ipc.socket_name.clone();
    let already_running = tokio_rt.block_on(async {
        match tokio::time::timeout(
            Duration::from_millis(800),
            send_ipc_command(&sock_name, &IpcCommand::ShowMainWindow),
        )
        .await
        {
            Ok(Ok(r)) => {
                tracing::debug!("Single-instance IPC probe response: {r:?}");
                true
            }
            _ => false,
        }
    });
    if already_running {
        tracing::info!("Speech Translate is already running — focused existing instance.");
        return Ok(());
    }

    // Check for an existing instance first so opening a shortcut twice doesn't prompt again.
    #[cfg(windows)]
    let elevation_warning = if startup_cfg.admin.always_request_admin
        && st_ui::platform::windows_elevation() == Some(false)
    {
        match st_ui::platform::restart_as_admin(start_minimized) {
            Ok(()) => return Ok(()),
            Err(message) => Some(message),
        }
    } else {
        None
    };

    // The GUI subsystem prevents a console flash, including for secondary launches.
    // Allocate one only for the primary instance when the user opts in.
    #[cfg(windows)]
    if startup_cfg.logging.show_console {
        // SAFETY: AllocConsole takes no pointers and only affects this process.
        if unsafe { windows_sys::Win32::System::Console::AllocConsole() } == 0 {
            tracing::warn!(
                "Could not open the Windows console: {}",
                std::io::Error::last_os_error()
            );
        }
    }

    let state = AppState::init(tokio_rt.handle().clone());
    #[cfg(windows)]
    if let Some(message) = elevation_warning {
        state
            .lock()
            .set_notice(st_ui::state::InfoSeverity::Warning, message);
    }
    install_shutdown_signal_handler(&tokio_rt, state.clone());
    let state_for_cleanup = state.clone();

    let cache_dir = state.lock().paths.cache_dir.clone();

    // Initialize native cross-platform System Tray icon + menu
    let tray_guard = init_system_tray(state.lock().ui_tx.clone(), &cache_dir);

    gpui_platform::application()
        .with_assets(FluentAssets)
        .run(move |cx: &mut App| {
            let (win_bounds, win_opts) = {
                let s = state.lock();
                let cfg = &s.config;
                let iw = cfg.initial_window_width.clamp(760.0, 3840.0);
                let ih = cfg.initial_window_height.clamp(520.0, 2160.0);
                let wb = if cfg.remember_window_size {
                    let w = cfg.last_window_width.unwrap_or(iw).clamp(760.0, 3840.0);
                    let h = cfg.last_window_height.unwrap_or(ih).clamp(520.0, 2160.0);
                    let base = if let (Some(x), Some(y)) = (cfg.last_window_x, cfg.last_window_y) {
                        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
                    } else {
                        Bounds::centered(None, size(px(w), px(h)), cx)
                    };
                    if cfg.last_window_fullscreen {
                        WindowBounds::Fullscreen(base)
                    } else if cfg.last_window_maximized {
                        WindowBounds::Maximized(base)
                    } else {
                        WindowBounds::Windowed(base)
                    }
                } else {
                    WindowBounds::Windowed(Bounds::centered(None, size(px(iw), px(ih)), cx))
                };
                let opts = st_ui::fluent::app_window_options(
                    cfg,
                    format!("Speech Translate v{}", st_ui::VERSION),
                    wb,
                    Some(size(px(760.0), px(520.0))),
                    !start_minimized,
                    !start_minimized,
                );
                (wb, opts)
            };
            let _ = win_bounds;
            let state_for_win = state.clone();
            tracing::info!("Opening main Speech Translate v2 window...");
            cx.spawn(async move |cx| {
                let res = cx.open_window(win_opts, move |window, cx| {
                    let st_close = state_for_win.clone();
                    window.on_window_should_close(cx, move |win, app_cx| {
                        // Persist main window size, position, maximized, and fullscreen state
                        {
                            let mut s = st_close.lock();
                            if s.config.remember_window_size {
                                let is_max = win.is_maximized();
                                let is_fs = win.is_fullscreen();
                                s.config.last_window_maximized = is_max;
                                s.config.last_window_fullscreen = is_fs;
                                if !is_max && !is_fs {
                                    if let Some((x, y, w, h)) =
                                        st_ui::platform::get_window_screen_rect_logical(win)
                                    {
                                        if w >= 600.0 && h >= 420.0 {
                                            s.config.last_window_x = Some(x);
                                            s.config.last_window_y = Some(y);
                                            s.config.last_window_width = Some(w);
                                            s.config.last_window_height = Some(h);
                                        }
                                    }
                                }
                                s.save_all();
                            }
                        }
                        let (close_to_tray, quitting) = {
                            let s = st_close.lock();
                            (s.config.close_to_tray, s.quitting)
                        };
                        if !close_to_tray && !quitting && st_close.lock().defer_quit_for_editor() {
                            return false;
                        }
                        if close_to_tray && !quitting {
                            let should_open_pip = {
                                let mut s = st_close.lock();
                                if s.config.notify_on_minimize_to_tray {
                                    s.set_notice(
                                        st_ui::state::InfoSeverity::Info,
                                        "Speech Translate is still running in the system tray.",
                                    );
                                }
                                s.auto_pip_action(true) == Some(true)
                            };
                            st_ui::platform::hide_window_to_tray(win);
                            if should_open_pip {
                                st_ui::quick_control_window::QuickControlWindow::open(
                                    st_close.clone(),
                                    app_cx,
                                );
                            }
                            false
                        } else {
                            st_asr::stop_whisper_server();
                            true
                        }
                    });
                    state_for_win.lock().main_window_handle = Some(window.window_handle());
                    cx.new(|cx| {
                        st_ui::platform::guard_window_input(window, cx);
                        st_ui::general_modals::ChangelogWindow::on_launch(
                            state_for_win.clone(),
                            start_minimized,
                            window,
                            cx,
                        );
                        SpeechTranslateApp::new_in_window(state_for_win, window, cx)
                    })
                });
                match res.await {
                    Ok(_) => {
                        tracing::info!("Main window opened successfully.");
                        if !start_minimized && !state.lock().config.onboarding_completed {
                            let st_ob = state.clone();
                            let _ = cx.update(|app| {
                                st_ui::general_modals::OnboardingWindow::open(st_ob, app);
                            });
                        } else if !start_minimized {
                            let _ = cx.update(|app| {
                                st_ui::SubtitleOverlayWindow::open_on_launch(state.clone(), app)
                            });
                        }
                    }
                    Err(e) => tracing::error!("Failed to open main window: {e:?}"),
                }
            })
            .detach();
            cx.activate(true);
        });

    drop(tray_guard);
    {
        let mut s = state_for_cleanup.lock();
        s.quitting = true;
        s.flush_dirty_save();
    }
    st_asr::stop_whisper_server();
    tokio_rt.shutdown_timeout(Duration::from_millis(500));
    tracing::info!("Speech Translate exited cleanly.");

    Ok(())
}

fn install_shutdown_signal_handler(
    tokio_rt: &tokio::runtime::Runtime,
    state: std::sync::Arc<parking_lot::Mutex<AppState>>,
) {
    let _guard = tokio_rt.enter();

    #[cfg(windows)]
    {
        let mut ctrl_c = match tokio::signal::windows::ctrl_c() {
            Ok(sig) => sig,
            Err(err) => {
                tracing::warn!("Could not register Ctrl+C signal handler: {err}");
                return;
            }
        };
        let mut ctrl_break = tokio::signal::windows::ctrl_break().ok();
        let mut ctrl_close = tokio::signal::windows::ctrl_close().ok();

        tokio_rt.spawn(async move {
            let reason = tokio::select! {
                _ = ctrl_c.recv() => "Ctrl+C",
                _ = async {
                    match ctrl_break.as_mut() {
                        Some(sig) => {
                            sig.recv().await;
                        }
                        None => std::future::pending::<()>().await,
                    }
                } => "Ctrl+Break",
                _ = async {
                    match ctrl_close.as_mut() {
                        Some(sig) => {
                            sig.recv().await;
                        }
                        None => std::future::pending::<()>().await,
                    }
                } => "console close",
            };
            trigger_graceful_shutdown(&state, reason);

            tokio::select! {
                _ = ctrl_c.recv() => {
                    tracing::warn!("Second Ctrl+C received — exiting immediately.");
                    std::process::exit(0);
                }
                _ = tokio::time::sleep(Duration::from_secs(3)) => {
                    tracing::warn!("Graceful shutdown timed out after 3s — exiting cleanly.");
                    std::process::exit(0);
                }
            }
        });
    }

    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigint = match signal(SignalKind::interrupt()) {
            Ok(sig) => sig,
            Err(err) => {
                tracing::warn!("Could not register SIGINT handler: {err}");
                return;
            }
        };
        let mut sigterm = signal(SignalKind::terminate()).ok();

        tokio_rt.spawn(async move {
            let reason = tokio::select! {
                _ = sigint.recv() => "SIGINT (Ctrl+C)",
                _ = async {
                    match sigterm.as_mut() {
                        Some(sig) => {
                            sig.recv().await;
                        }
                        None => std::future::pending::<()>().await,
                    }
                } => "SIGTERM",
            };
            trigger_graceful_shutdown(&state, reason);

            tokio::select! {
                _ = sigint.recv() => {
                    tracing::warn!("Second SIGINT received — exiting immediately.");
                    std::process::exit(0);
                }
                _ = tokio::time::sleep(Duration::from_secs(3)) => {
                    tracing::warn!("Graceful shutdown timed out after 3s — exiting cleanly.");
                    std::process::exit(0);
                }
            }
        });
    }
}

fn trigger_graceful_shutdown(state: &std::sync::Arc<parking_lot::Mutex<AppState>>, reason: &str) {
    tracing::info!("Received {reason} — shutting down gracefully...");
    let ui_tx = {
        let mut s = state.lock();
        s.quitting = true;
        s.flush_dirty_save();
        s.save_all();
        s.ui_tx.clone()
    };
    st_asr::stop_whisper_server();
    let _ = ui_tx.send(UiEvent::QuitApp);
}

fn init_system_tray(
    ui_tx: tokio::sync::mpsc::UnboundedSender<UiEvent>,
    cache_dir: &std::path::Path,
) -> Option<TrayIcon> {
    const EMBEDDED_ICON_ICO: &[u8] = include_bytes!("../../../assets/icon.ico");
    let menu = Menu::new();
    let show_item = MenuItem::with_id("tray-show", "Show Speech Translate", true, None);
    let rec_item = MenuItem::with_id("tray-rec", "Toggle Live Capture", true, None);
    let ov_item = MenuItem::with_id("tray-ov", "Toggle Subtitle Overlay", true, None);
    let set_item = MenuItem::with_id("tray-settings", "Settings", true, None);
    let quit_item = MenuItem::with_id("tray-quit", "Quit", true, None);
    let _ = menu.append(&show_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&rec_item);
    let _ = menu.append(&ov_item);
    let _ = menu.append(&set_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);

    // Load the real embedded Speech Translate icon (`assets/icon.ico`) on Windows, with clean RGBA fallback on other OSes
    let ico_path = cache_dir.join("app_icon.ico");
    let _ = std::fs::write(&ico_path, EMBEDDED_ICON_ICO);

    #[cfg(target_os = "windows")]
    let icon = Icon::from_path(&ico_path, Some((32, 32)))
        .ok()
        .or_else(|| {
            let rgba = vec![0x22u8; 32 * 32 * 4];
            Icon::from_rgba(rgba, 32, 32).ok()
        })?;
    #[cfg(not(target_os = "windows"))]
    let icon = {
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32usize {
            for x in 0..32usize {
                let idx = (y * 32 + x) * 4;
                let in_box = (2..=29).contains(&x) && (2..=29).contains(&y);
                let is_wave = ((x == 9 || x == 10) && (12..=20).contains(&y))
                    || ((x == 13 || x == 14) && (8..=24).contains(&y))
                    || ((x == 17 || x == 18) && (6..=26).contains(&y))
                    || ((x == 21 || x == 22) && (11..=21).contains(&y));
                if is_wave {
                    rgba[idx] = 0x22;
                    rgba[idx + 1] = 0xd3;
                    rgba[idx + 2] = 0xee;
                    rgba[idx + 3] = 0xff;
                } else if in_box {
                    rgba[idx] = 0x20;
                    rgba[idx + 1] = 0x20;
                    rgba[idx + 2] = 0x24;
                    rgba[idx + 3] = 0xff;
                }
            }
        }
        Icon::from_rgba(rgba, 32, 32).ok()?
    };
    let tray = TrayIconBuilder::new()
        .with_tooltip(format!("Speech Translate v{}", st_ui::VERSION))
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(icon)
        .build()
        .ok()?;

    // Poll tray clicks & menu items on a tiny background thread
    std::thread::spawn(move || {
        let menu_rx = MenuEvent::receiver();
        let tray_rx = TrayIconEvent::receiver();
        loop {
            while let Ok(ev) = menu_rx.try_recv() {
                match ev.id.0.as_str() {
                    "tray-show" => {
                        let _ = ui_tx.send(UiEvent::ShowMainWindow);
                    }
                    "tray-rec" => {
                        let _ = ui_tx.send(UiEvent::RecordToggle);
                    }
                    "tray-ov" => {
                        let _ = ui_tx.send(UiEvent::ToggleOverlay);
                    }
                    "tray-settings" => {
                        let _ = ui_tx.send(UiEvent::ShowMainWindow);
                        let _ = ui_tx.send(UiEvent::OpenSettingsSection(SettingsSection::General));
                    }
                    "tray-quit" => {
                        let _ = ui_tx.send(UiEvent::QuitApp);
                    }
                    _ => {}
                }
            }
            while let Ok(ev) = tray_rx.try_recv() {
                if matches!(
                    ev,
                    TrayIconEvent::Click {
                        button: tray_icon::MouseButton::Left,
                        button_state: tray_icon::MouseButtonState::Up,
                        ..
                    }
                ) {
                    let _ = ui_tx.send(UiEvent::ToggleMainWindow);
                }
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    });

    Some(tray)
}

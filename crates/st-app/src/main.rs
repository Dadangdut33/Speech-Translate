use gpui::*;
use st_ipc::{IpcCommand, send_ipc_command};
use st_ui::{AppState, FluentAssets, SpeechTranslateApp, state::SettingsSection, state::UiEvent};
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,st_core=debug,st_audio=debug,st_asr=debug".into()),
        )
        .init();

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("st-async-worker")
        .build()?;

    // Fast single-instance check BEFORE heavy init (audio/GPU/SQLite):
    // if an instance is already listening on our IPC socket, ask it to show/focus its Main Window and exit immediately!
    let boot = st_core::AppPaths::resolve(None, None);
    let sock_name = st_core::AppConfig::load_or_create(&boot.config_file())
        .ipc
        .socket_name;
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

    let state = AppState::init(tokio_rt.handle().clone());

    let cache_dir = state.lock().paths.cache_dir.clone();

    // Initialize native cross-platform System Tray icon + menu
    let _tray_guard = init_system_tray(state.lock().ui_tx.clone(), &cache_dir);

    gpui_platform::application()
        .with_assets(FluentAssets)
        .run(move |cx: &mut App| {
            let (win_bounds, init_w, init_h) = {
                let s = state.lock();
                let cfg = &s.config;
                let iw = cfg.initial_window_width.clamp(760.0, 3840.0);
                let ih = cfg.initial_window_height.clamp(520.0, 2160.0);
                if cfg.remember_window_size {
                    let w = cfg.last_window_width.unwrap_or(iw).clamp(760.0, 3840.0);
                    let h = cfg.last_window_height.unwrap_or(ih).clamp(520.0, 2160.0);
                    let base = if let (Some(x), Some(y)) = (cfg.last_window_x, cfg.last_window_y) {
                        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
                    } else {
                        Bounds::centered(None, size(px(w), px(h)), cx)
                    };
                    let wb = if cfg.last_window_fullscreen {
                        WindowBounds::Fullscreen(base)
                    } else if cfg.last_window_maximized {
                        WindowBounds::Maximized(base)
                    } else {
                        WindowBounds::Windowed(base)
                    };
                    (wb, w, h)
                } else {
                    (
                        WindowBounds::Windowed(Bounds::centered(None, size(px(iw), px(ih)), cx)),
                        iw,
                        ih,
                    )
                }
            };
            let _ = (init_w, init_h);
            let state_for_win = state.clone();
            tracing::info!("Opening main Speech Translate v2 window...");
            cx.spawn(async move |cx| {
                let res = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(win_bounds),
                        titlebar: Some(TitlebarOptions {
                            title: Some("Speech Translate v2.0.0".into()),
                            ..Default::default()
                        }),
                        show: true,
                        focus: true,
                        ..Default::default()
                    },
                    move |window, cx| {
                        let st_close = state_for_win.clone();
                        window.on_window_should_close(cx, move |win, _cx| {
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
                            if close_to_tray && !quitting {
                                st_ui::platform::hide_window_to_tray(win);
                                false
                            } else {
                                true
                            }
                        });
                        state_for_win.lock().main_window_handle = Some(window.window_handle());
                        cx.new(|cx| SpeechTranslateApp::new(state_for_win, cx))
                    },
                );
                match res.await {
                    Ok(_) => tracing::info!("Main window opened successfully."),
                    Err(e) => tracing::error!("Failed to open main window: {e:?}"),
                }
            })
            .detach();
            cx.activate(true);
        });

    Ok(())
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
    let icon = Icon::from_path(&ico_path, Some((32, 32))).ok().or_else(|| {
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
        .with_tooltip("Speech Translate v2.0.0")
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

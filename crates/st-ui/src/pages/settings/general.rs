use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::ThemeMode;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Remaining Clean Settings Sections (General, Appearance, AudioVad, Tts, Proxy, Hotkeys, Overlays, IPC)
// ---------------------------------------------------------------------------
pub(super) fn render_general(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, paths) = {
        let s = app.state.lock();
        (s.config.clone(), s.paths.clone())
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("General"))
        .child(setting_card(
            t,
            "storage",
            "App Base Data Directory",
            format!(
                "{} · Sub-folders automatically follow {{base_dir}}/{{feature}}/{{sub}}",
                paths.base_dir.display()
            ),
            guarded_btn(
                t,
                "gen-change-base",
                true,
                ActionGuard::ready("Relocate the entire Speech Translate data directory"),
                cx.listener(|this, _, _, _| {
                    let st = this.state.clone();
                    std::thread::spawn(move || {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title("Choose Speech Translate Base Data Directory")
                            .pick_folder()
                        {
                            let mut s = st.lock();
                            if let Err(e) = s.relocate_base_dir(dir) {
                                s.set_notice(
                                    InfoSeverity::Error,
                                    format!("Failed to relocate base dir: {e}"),
                                );
                            }
                            s.notify_ui();
                        }
                    });
                }),
            )
            .child("Change Folder..."),
        ).locate(app,t,"app-base-data-directory"))
        .child(setting_card(
            t,
            "globe",
            "Show language flags",
            "Display country/language flags next to language names in dropdowns and toolbar triggers.",
            div()
                .id("gen-lang-flags")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.show_language_flags = !s.config.show_language_flags;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.show_language_flags)),
        ).locate(app,t,"show-language-flags"))
        .child(setting_card(
            t,
            "translate",
            "Show language codes",
            "Display ISO codes (such as [EN], [JA], [ID]) alongside language names in selectors.",
            div()
                .id("gen-lang-codes")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.show_language_codes = !s.config.show_language_codes;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.show_language_codes)),
        ).locate(app,t,"show-language-codes"))
        .child(setting_card(
            t,
            "layout",
            "Remember previous window size & state",
            "Restore the main window's last dimensions, position, maximized, and fullscreen state on launch.",
            div()
                .id("gen-rem-win")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.remember_window_size = !s.config.remember_window_size;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.remember_window_size)),
        ).locate(app,t,"remember-previous-window-size-state"))
        .child(setting_card(
            t,
            "overlay",
            "Initial Window Size",
            format!(
                "Default startup size ({:.0} x {:.0} px) when Remember Window Size is off or on first launch.",
                cfg.initial_window_width, cfg.initial_window_height
            ),
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    combo_trigger(
                        t,
                        format!(
                            "{:.0} x {:.0}",
                            cfg.initial_window_width, cfg.initial_window_height
                        ),
                        false,
                    )
                    .id("gen-init-size-cb")
                    .w(px(148.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let (cw, ch) = {
                                let s = this.state.lock();
                                (s.config.initial_window_width, s.config.initial_window_height)
                            };
                            let presets = [
                                ("1024x680", "1024 x 680 (Compact)"),
                                ("1240x760", "1240 x 760 (Default)"),
                                ("1440x860", "1440 x 860 (Wide)"),
                                ("1600x940", "1600 x 940 (Large)"),
                                ("1920x1080", "1920 x 1080 (Full HD)"),
                            ];
                            let cur_key = format!("{cw:.0}x{ch:.0}");
                            let opts = presets
                                .into_iter()
                                .map(|(k, lbl)| DropdownOption::simple(k, lbl, cur_key == k))
                                .collect();
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(win, ev.position, 210.0),
                                    width: 210.0,
                                    max_height: 220.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        if let Some((w_s, h_s)) = val.split_once('x') {
                                            if let (Ok(w), Ok(h)) = (w_s.parse::<f32>(), h_s.parse::<f32>()) {
                                                let mut s = st_cb.lock();
                                                s.config.initial_window_width = w.clamp(760.0, 3840.0);
                                                s.config.initial_window_height = h.clamp(520.0, 2160.0);
                                                s.save_all();
                                            }
                                        }
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-w-dn")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_width = (s.config.initial_window_width - 40.0).max(760.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("W-"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-w-up")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_width = (s.config.initial_window_width + 40.0).min(3840.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("W+"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-h-dn")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_height = (s.config.initial_window_height - 40.0).max(520.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("H-"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-h-up")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_height = (s.config.initial_window_height + 40.0).min(2160.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("H+"),
                ),
        ).locate(app,t,"initial-window-size"))
        .child(setting_card(
            t,
            "overlay",
            "Close to system tray",
            "Keep Speech Translate running quietly in the system tray when clicking the window close button (X).",
            div()
                .id("gen-close-tray")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.close_to_tray = !s.config.close_to_tray;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.close_to_tray)),
        ).locate(app,t,"close-to-system-tray"))
        .child(setting_card(
            t,
            "info",
            "Notify when minimized to tray",
            "Show a notification when closing the window keeps Speech Translate running in the background.",
            div()
                .id("gen-notify-tray")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.notify_on_minimize_to_tray = !s.config.notify_on_minimize_to_tray;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.notify_on_minimize_to_tray)),
        ).locate(app,t,"notify-when-minimized-to-tray"))
        .child(setting_card(
            t,
            "sparkles",
            "Setup & Onboarding",
            "Re-open the guided setup wizard to review speech engines, runtimes, audio devices, and overlay modes.",
            fluent_btn(t, false)
                .id("gen-redo-onboard")
                .on_click(cx.listener(|this, _, _, cx| {
                    crate::general_modals::OnboardingWindow::open(this.state.clone(), cx);
                }))
                .child("Redo onboarding..."),
        ).locate(app,t,"setup-onboarding"))
        .child(setting_card(
            t,
            "terminal",
            "Release Notes & Changelog",
            "Browse Speech Translate version history, new features, and fixes in a timeline viewer.",
            fluent_btn(t, false)
                .id("gen-view-changelog")
                .on_click(cx.listener(|this, _, _, cx| {
                    crate::general_modals::ChangelogWindow::open(this.state.clone(), cx);
                }))
                .child("View Changelog..."),
        ).locate(app,t,"release-notes-changelog"))
        .child(setting_card(
            t,
            "download",
            "Check for updates on launch",
            "Automatically check GitHub Releases for newer Speech Translate versions when the app starts.",
            div()
                .id("gen-check-upd")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.check_updates_on_start = !s.config.check_updates_on_start;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.check_updates_on_start)),
        ).locate(app,t,"check-for-updates-on-launch"))
}

pub(super) fn render_startup(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, _paths) = {
        let s = app.state.lock();
        (s.config.clone(), s.paths.clone())
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Startup & permissions"))
        .when(cfg!(windows), |d| d
        .child(div().pt(px(8.0)).text_sm().font_weight(FontWeight::BOLD).text_color(t.text_primary).child("Administrator mode"))
        .child({
            let elevation = crate::platform::windows_elevation();
            let is_admin = elevation == Some(true);
            setting_card(
                t,
                "shield",
                match elevation {
                    Some(true) => "Running as administrator",
                    Some(false) => "Running as a standard user",
                    None => "Could not check process privileges",
                },
                if is_admin {
                    "Elevated session active — global shortcuts also work over elevated apps."
                } else {
                    "Administrator mode can help global shortcuts work while an elevated Windows app has focus."
                },
                guarded_btn(
                    t,
                    "gen-admin-restart",
                    false,
                    ActionGuard::check(
                        cfg!(target_os = "windows") && !is_admin,
                        "Relaunch Speech Translate with Administrator privileges",
                        if !cfg!(target_os = "windows") {
                            "Administrator relaunch is only applicable on Windows"
                        } else {
                            "Already running as Administrator"
                        },
                    ),
                    cx.listener(|this, _, _, _| {
                        let state = this.state.clone();
                        std::thread::spawn(move || {
                            let result = crate::platform::restart_as_admin();
                            let mut s = state.lock();
                            match result {
                                Ok(()) => { let _ = s.ui_tx.send(crate::state::UiEvent::QuitApp); }
                                Err(e) => { s.set_notice(InfoSeverity::Warning, e); s.notify_ui(); }
                            }
                        });
                    }),
                )
                .child(if is_admin {
                    "Elevated"
                } else {
                    "Restart as administrator"
                }),
            ).locate(app,t,"administrator-mode")
        })
        .child(setting_card(
            t,
            "lock",
            "Always request administrator mode",
            "Prompt for elevation when launching Speech Translate (Windows only).",
            div()
                .id("gen-admin-always")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.admin.always_request_admin = !s.config.admin.always_request_admin;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.admin.always_request_admin)),
        ).locate(app,t,"always-request-administrator-mode"))
        .child(setting_card(
            t,
            "help",
            "Warn when an elevated app is active",
            "Show a notification when Windows UIPI may block global shortcuts.",
            div()
                .id("gen-admin-warn")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.admin.warn_elevated_app = !s.config.admin.warn_elevated_app;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.admin.warn_elevated_app)),
        ).locate(app,t,"warn-when-an-elevated-app-is-active"))
        )
        .when(cfg!(target_os = "macos"), |d| d.child(div().text_sm().child(
            "Manage Speech Translate in System Settings → General → Login Items."
        )))
        .when(cfg!(any(windows, target_os = "linux")), |d| d
        .child(div().pt(px(8.0)).text_sm().font_weight(FontWeight::BOLD).text_color(t.text_primary).child("System Integration"))
        .child(setting_card(
            t,
            "zap",
            "Run at system startup",
            "Automatically launch Speech Translate when you log into your computer.",
            div()
                .id("gen-sys-startup")
                .on_click(cx.listener(|this, _, _, cx| {
                    let (next, bg) = {
                        let mut s = this.state.lock();
                        s.config.system_integration.run_at_startup =
                            !s.config.system_integration.run_at_startup;
                        s.save_all();
                        (
                            s.config.system_integration.run_at_startup,
                            s.config.system_integration.start_in_background,
                        )
                    };
                    if let Err(e) = crate::platform::apply_system_startup(next, bg) {
                        this.state.lock().set_notice(InfoSeverity::Warning, e);
                    }
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.system_integration.run_at_startup)),
        ).locate(app,t,"run-at-system-startup"))
        .child(setting_card(
            t,
            "download",
            "Start in background on system startup",
            "When Run at system startup is enabled, launch silently in the system tray at login (--minimized).",
            div()
                .id("gen-sys-bg")
                .on_click(cx.listener(|this, _, _, cx| {
                    let (run, bg) = {
                        let mut s = this.state.lock();
                        s.config.system_integration.start_in_background =
                            !s.config.system_integration.start_in_background;
                        s.save_all();
                        (
                            s.config.system_integration.run_at_startup,
                            s.config.system_integration.start_in_background,
                        )
                    };
                    if run {
                        let _ = crate::platform::apply_system_startup(true, bg);
                    }
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.system_integration.start_in_background)),
        ).locate(app,t,"start-in-background"))
        )
        .when(cfg!(windows), |d| d.child(setting_card(
            t,
            "shield",
            "Run as administrator at system startup",
            "Launch elevated at Windows sign-in when global shortcuts must target elevated windows.",
            div()
                .id("gen-sys-admin-start")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.system_integration.run_admin_at_startup =
                        !s.config.system_integration.run_admin_at_startup;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.system_integration.run_admin_at_startup)),
        ).locate(app,t,"run-as-administrator-at-system-startup")))
}

pub(super) fn render_appearance(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let cfg = app.state.lock().config.clone();
    let theme_lbl = match cfg.theme {
        ThemeMode::Dark => "Dark Charcoal",
        ThemeMode::Light => "Light Fluent",
        ThemeMode::System => "Follow System",
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .child("Appearance"),
        )
        .child(
            setting_card(
                t,
                "sliders",
                "Theme Mode",
                "Choose between Dark Charcoal, Light Fluent, or System theme.",
                combo_trigger(t, theme_lbl, false)
                    .id("app-theme-cb")
                    .w(px(160.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let cur = this.state.lock().config.theme;
                            let opts = vec![
                                DropdownOption::simple(
                                    "dark",
                                    "Dark Charcoal",
                                    cur == ThemeMode::Dark,
                                ),
                                DropdownOption::simple(
                                    "light",
                                    "Light Fluent",
                                    cur == ThemeMode::Light,
                                ),
                                DropdownOption::simple(
                                    "system",
                                    "Follow System",
                                    cur == ThemeMode::System,
                                ),
                            ];
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(
                                        win,
                                        ev.position,
                                        170.0,
                                    ),
                                    width: 170.0,
                                    max_height: 150.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        let mut s = st_cb.lock();
                                        s.config.theme = match val.as_str() {
                                            "light" => ThemeMode::Light,
                                            "system" => ThemeMode::System,
                                            _ => ThemeMode::Dark,
                                        };
                                        s.save_all();
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
            )
            .locate(app, t, "theme-mode"),
        )
        .child(
            setting_card(
                t,
                "edit",
                "Interface font",
                "Applies to app windows and menus. Missing fonts fall back to the system default.",
                combo_trigger(
                    t,
                    if cfg.ui_font_family.is_empty() {
                        "System default".to_string()
                    } else {
                        cfg.ui_font_family.clone()
                    },
                    false,
                )
                .id("app-font-cb")
                .debug_selector(|| "app-font-cb".into())
                .w(px(220.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let state = this.state.clone();
                        let current = state.lock().config.ui_font_family.clone();
                        let mut options = vec![DropdownOption::simple(
                            "",
                            "System default",
                            current.is_empty(),
                        )];
                        options.extend(
                            win.text_system()
                                .all_font_names()
                                .iter()
                                .filter(|name| {
                                    !name.starts_with(['.', '@']) && !name.trim().is_empty()
                                })
                                .map(|name| DropdownOption::simple(name, name, *name == current)),
                        );
                        DropdownPopupWindow::open(
                            state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 320.),
                                width: 320.,
                                max_height: 400.,
                                searchable: true,
                                options,
                                on_select: Arc::new(move |family| {
                                    let mut s = state.lock();
                                    s.config.ui_font_family = family;
                                    s.save_all();
                                    s.notify_ui();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
            )
            .locate(app, t, "interface-font"),
        )
        .when(cfg!(windows), |d| {
            d.child(
                setting_card(
                    t,
                    "overlay",
                    "Windows 11 Mica Backdrop",
                    "Apply native DWM Mica material on Windows 11 builds >= 22621.",
                    div()
                        .id("app-mica-btn")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.enable_mica_backdrop = !s.config.enable_mica_backdrop;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, cfg.enable_mica_backdrop)),
                )
                .locate(app, t, "windows-11-mica-backdrop"),
            )
        })
}

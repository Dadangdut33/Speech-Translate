use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::*;
#[cfg(any(windows, target_os = "linux"))]
use {
    crate::pages::settings_search::Locate,
    crate::platform::login::{self, Change},
    crate::state::InfoSeverity,
    gpui::prelude::FluentBuilder,
};

pub(super) fn render_startup(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let body = div().flex().flex_col().gap(px(8.)).child(
        div()
            .text_lg()
            .font_weight(FontWeight::BOLD)
            .child("Startup & permissions"),
    );
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (app, cx);
        body.child(
            div()
                .text_sm()
                .child("Manage Speech Translate in System Settings → General → Login Items."),
        )
    }
    #[cfg(any(windows, target_os = "linux"))]
    {
        let (cfg, pending) = {
            let s = app.state.lock();
            (s.config.system_integration.clone(), s.startup_pending)
        };
        #[cfg(windows)]
        let elevated = crate::platform::windows_elevation() == Some(true);
        #[cfg(not(windows))]
        let elevated = false;
        #[cfg(windows)]
        let body = body.child(administrator(app, t, pending, cx));
        let mut body = body.child(
            div()
                .pt(px(8.))
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .child("System integration"),
        );
        let card = |id: &'static str,
                    change: Change,
                    icon: &'static str,
                    title: &'static str,
                    description: &'static str,
                    on: bool| {
            let allowed = change.next(&cfg, elevated).is_ok();
            let control = div()
                .id(id)
                .debug_selector(move || id.into())
                .when(!allowed || pending, |d| d.opacity(0.45))
                .when(allowed && !pending, |d| {
                    d.cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            update_login(this, change, elevated);
                            cx.notify();
                        }))
                })
                .child(fluent_switch(t, on));
            setting_card(
                t,
                icon,
                title,
                if allowed {
                    description
                } else {
                    "Restart as administrator to change elevated startup."
                },
                control,
            )
        };
        body = body
            .child(
                card(
                    "gen-sys-startup",
                    Change::Enabled,
                    "zap",
                    "Run at system startup",
                    "Launch Speech Translate when you sign in.",
                    cfg.run_at_startup,
                )
                .locate(app, t, "run-at-system-startup"),
            )
            .child(
                card(
                    "gen-sys-bg",
                    Change::Background,
                    "download",
                    "Start in background on system startup",
                    "Start in the system tray when you sign in.",
                    cfg.start_in_background,
                )
                .locate(app, t, "start-in-background"),
            );
        #[cfg(windows)]
        {
            let admin = card(
                "gen-sys-admin-start",
                Change::Elevated,
                "shield",
                "Run as administrator at system startup",
                "Use a Windows scheduled task for your account. Turning this on also enables startup at sign-in.",
                cfg.run_admin_at_startup,
            );
            body = body.child(admin.locate(app, t, "run-as-administrator-at-system-startup"));
        }
        body
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn update_login(app: &SpeechTranslateApp, change: Change, elevated: bool) {
    let state = app.state.clone();
    let (old, new) = {
        let mut s = state.lock();
        if s.startup_pending {
            return;
        }
        let old = s.config.system_integration.clone();
        let Ok(next) = change.next(&old, elevated) else {
            return;
        };
        s.startup_pending = true;
        (old, next)
    };
    std::thread::spawn(move || {
        let result = login::apply(&old, &new);
        let mut s = state.lock();
        s.startup_pending = false;
        match result {
            Ok(()) => {
                s.config.system_integration = new;
                s.save_all();
                s.notify_ui();
            }
            Err(err) => s.set_notice(InfoSeverity::Warning, err),
        }
    });
}

#[cfg(windows)]
fn administrator(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    pending: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, unsaved) = {
        let s = app.state.lock();
        (s.config.admin.clone(), s.editor.dirty() || s.editor.saving)
    };
    let elevation = crate::platform::windows_elevation();
    let reason = if pending {
        "A startup change is in progress"
    } else if unsaved {
        "Save your subtitle edits before restarting"
    } else if elevation.is_none() {
        "Could not check process privileges"
    } else {
        "Already running as administrator"
    };
    let restart = guarded_btn(
        t,
        "gen-admin-restart",
        false,
        ActionGuard::check(
            elevation == Some(false) && !pending && !unsaved,
            "Restart with Windows administrator privileges",
            reason,
        ),
        cx.listener(|this, _, _, cx| {
            let state = this.state.clone();
            {
                let mut s = state.lock();
                if s.startup_pending || s.editor.dirty() || s.editor.saving {
                    return;
                }
                s.flush_dirty_save();
                s.startup_pending = true;
            }
            std::thread::spawn(move || {
                let result = crate::platform::restart_as_admin(false);
                let mut s = state.lock();
                s.startup_pending = false;
                match result {
                    Ok(()) => {
                        let _ = s.ui_tx.send(crate::state::UiEvent::QuitApp);
                    }
                    Err(message) => s.set_notice(InfoSeverity::Warning, message),
                }
            });
            cx.notify();
        }),
    )
    .child(if elevation == Some(true) {
        "Elevated"
    } else {
        "Restart as administrator"
    });
    let title = match elevation {
        Some(true) => "Running as administrator",
        Some(false) => "Running as a standard user",
        None => "Could not check process privileges",
    };
    let request = div()
        .id("gen-admin-always")
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            {
                let mut s = this.state.lock();
                s.config.admin.always_request_admin = !s.config.admin.always_request_admin;
                s.save_all();
            }
            cx.notify();
        }))
        .child(fluent_switch(t, cfg.always_request_admin));
    let warn = div()
        .id("gen-admin-warn")
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            {
                let mut s = this.state.lock();
                s.config.admin.warn_elevated_app = !s.config.admin.warn_elevated_app;
                s.save_all();
            }
            cx.notify();
        }))
        .child(fluent_switch(t, cfg.warn_elevated_app));
    let status = setting_card(
        t,
        "shield",
        title,
        "Administrator mode can help global shortcuts work when another elevated app has focus.",
        restart,
    );
    let request = setting_card(
        t,
        "lock",
        "Always request administrator mode",
        "Ask Windows for permission on launch. Cancelling keeps the app open as a standard user.",
        request,
    );
    let warn = setting_card(
        t,
        "help",
        "Warn when an elevated app is active",
        "Show a warning when the active window has higher privileges and might block shortcuts.",
        warn,
    );
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .pt(px(8.))
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .child("Administrator mode"),
        )
        .child(status.locate(app, t, "administrator-mode"))
        .child(request.locate(app, t, "always-request-administrator-mode"))
        .child(warn.locate(app, t, "warn-when-an-elevated-app-is-active"))
}

//! Version discovery and controls for the app-managed Argos environment.
use super::super::local_table as table;
use super::*;

pub(super) fn check(app: &SpeechTranslateApp, manual: bool) {
    let state = app.state.clone();
    let (rt, dirs) = {
        let mut s = state.lock();
        if s.argos_checking {
            return;
        }
        s.argos_checking = true;
        (s.tokio_rt.clone(), s.paths.clone())
    };
    let online = app.catalog_online;
    rt.spawn(async move {
        let cached = argos::cached_releases(&dirs).await;
        {
            let mut s = state.lock();
            if paths(&dirs) != paths(&s.paths) {
                s.argos_checking = false;
                return;
            }
            s.argos_releases = cached;
            s.argos_checking = online;
            s.notify_ui();
        }
        if !online {
            return;
        }
        let (versions, warnings) = argos::check_releases(&dirs).await;
        let mut s = state.lock();
        s.argos_checking = false;
        if paths(&dirs) == paths(&s.paths) {
            s.argos_releases = versions;
            if manual {
                if warnings.is_empty() {
                    s.set_notice(
                        InfoSeverity::Success,
                        "Checked Argos Translate and uv versions.",
                    );
                } else {
                    s.set_notice(InfoSeverity::Warning, warnings.join(" "));
                }
            }
        }
        s.notify_ui();
    });
}

fn picker(
    t: FluentTheme,
    releases: &argos::Releases,
    selected: &str,
    busy: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let latest = releases
        .latest()
        .map_or("Latest".into(), |v| format!("Latest ({v})"));
    let label = if selected.is_empty() {
        latest.clone()
    } else {
        selected.to_owned()
    };
    let mut options = vec![DropdownOption::simple("", latest, selected.is_empty())];
    options.extend(
        releases
            .argos
            .iter()
            .map(|v| DropdownOption::simple(v.clone(), v.clone(), v == selected)),
    );
    combo_trigger(t, label, false)
        .id("argos-version")
        .debug_selector(|| "argos-version".into())
        .w(px(152.))
        .h(px(28.))
        .when(busy, |d| d.opacity(0.5))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                if busy {
                    return;
                }
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 200.),
                        width: 200.,
                        max_height: 280.,
                        searchable: options.len() > 10,
                        options: options.clone(),
                        on_select: Arc::new(move |version| {
                            let mut s = state.lock();
                            s.config.argos_version = version;
                            s.mark_save_dirty();
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        )
}

pub(super) fn render(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    ready: bool,
    busy: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (folder, installed, uv, selected, releases, checking) = {
        let s = app.state.lock();
        (
            s.paths.runtimes_dir.join("argos"),
            s.argos_catalog.argos_version.clone(),
            s.argos_catalog.uv_version.clone(),
            s.config.argos_version.clone(),
            s.argos_releases.clone(),
            s.argos_checking,
        )
    };
    let target = if selected.is_empty() {
        releases.latest()
    } else {
        Some(selected.as_str())
    };
    let switching = target.is_some() && target != installed.as_deref();
    let open = guarded_btn(
        t,
        "argos-folder",
        false,
        ActionGuard::check(
            ready || uv.is_some() || installed.is_some(),
            "Open the private runtime folder",
            "Install uv or Argos first",
        ),
        cx.listener(move |this, _, _, _| table::open_folder(this, folder.clone(), false)),
    )
    .debug_selector(|| "argos-folder".into())
    .child(fluent_icon("folder", 13., t.text_primary))
    .child("Open folder");
    let check_btn = guarded_btn(
        t,
        "argos-check-versions",
        false,
        ActionGuard::check(
            !checking && !busy,
            "Check PyPI and GitHub for stable releases",
            "A check or setup is in progress",
        ),
        cx.listener(|this, _, _, cx| {
            check(this, true);
            cx.notify();
        }),
    )
    .child(if checking {
        "Checking…"
    } else {
        "Check versions"
    });
    let install_label = if busy {
        "Cancel"
    } else if !ready {
        "Install runtime"
    } else if switching {
        if selected.is_empty() {
            "Update Argos"
        } else {
            "Switch version"
        }
    } else {
        "Repair"
    };
    let install = fluent_btn(t, !ready || switching)
        .id("argos-install")
        .debug_selector(|| "argos-install".into())
        .on_click(cx.listener(move |this, _, _, cx| {
            if busy {
                if let Some(c) = this.state.lock().runtime_cancels.get(JOB) {
                    c.cancel();
                }
            } else {
                run(this, Action::Install);
            }
            cx.notify();
        }))
        .child(install_label);
    let argos_status = match installed.as_deref() {
        Some(v) if ready => format!("Installed {v} · CPU. Packs follow the installed version."),
        Some(v) => format!("Detected {v}. Repair this environment to use it."),
        None => "Choose a release to install with private Python 3.12.".into(),
    };
    let uv_status = match (&uv, &releases.uv) {
        (Some(current), Some(latest)) if releases.uv_update(current) => {
            format!("Installed {current} · {latest} available")
        }
        (Some(current), _) => format!("Installed {current} · Used only for Argos setup"),
        _ => "Installed automatically with Argos Translate.".into(),
    };
    let current = uv
        .as_deref()
        .is_some_and(|v| releases.uv.is_some() && !releases.uv_update(v));
    let update = guarded_btn(
        t,
        "argos-update-uv",
        false,
        ActionGuard::check(
            !busy && !current,
            "Install the latest stable uv in the app runtime folder",
            if busy {
                "Setup is in progress"
            } else {
                "Already up to date. Check versions to look for a new release."
            },
        ),
        cx.listener(|this, _, _, cx| {
            run(this, Action::UpdateUv);
            cx.notify();
        }),
    )
    .debug_selector(|| "argos-update-uv".into())
    .child(if uv.is_none() {
        "Install uv"
    } else if current {
        "Up to date"
    } else {
        "Update uv"
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Local runtime"),
                )
                .child(div().flex_1())
                .child(check_btn)
                .child(open),
        )
        .child(
            setting_card(
                t,
                "cpu",
                "Argos Translate",
                argos_status,
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(picker(t, &releases, &selected, busy, cx))
                    .child(install),
            )
            .locate(app, t, "argos-runtime"),
        )
        .child(setting_card(
            t,
            "download",
            "uv package manager",
            uv_status,
            update,
        ))
}

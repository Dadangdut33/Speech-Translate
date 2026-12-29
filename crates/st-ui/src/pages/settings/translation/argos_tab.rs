use super::*;
use crate::state::{AppState, InfoSeverity};
use st_models::{RuntimeInstallPhase, RuntimeInstallProgress};
use st_translate::argos::{self, Pack};
use tokio_util::sync::CancellationToken;

const JOB: &str = "Argos Translate";
enum Action {
    Inspect,
    Install,
    Refresh,
    Download(Pack),
}

fn paths(p: &st_core::AppPaths) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    (
        p.runtimes_dir.clone(),
        p.models_dir.clone(),
        p.cache_dir.clone(),
    )
}

fn run(app: &SpeechTranslateApp, action: Action) {
    let state = app.state.clone();
    let inspect = matches!(action, Action::Inspect);
    let token = CancellationToken::new();
    let (rt, dirs) = {
        let mut s = state.lock();
        if s.runtime_cancels.contains_key(JOB) {
            return;
        }
        if !inspect {
            s.runtime_cancels.insert(JOB.into(), token.clone());
            s.push_runtime_log("Starting Argos Translate setup…");
        }
        s.argos_loaded = Some(paths(&s.paths));
        s.notify_ui();
        (s.tokio_rt.clone(), s.paths.clone())
    };
    rt.spawn(async move {
        let progress = |title: &str, bytes: u64, total: Option<u64>| {
            let mut s = state.lock();
            if !s.runtime_cancels.contains_key(JOB) {
                return;
            }
            if bytes == 0 {
                s.push_runtime_log(title);
            }
            s.runtime_installs.insert(
                JOB.into(),
                RuntimeInstallProgress {
                    pack_id: JOB.into(),
                    filename: title.into(),
                    phase: if bytes > 0 {
                        RuntimeInstallPhase::Downloading
                    } else {
                        RuntimeInstallPhase::Preparing
                    },
                    processed_bytes: bytes,
                    total_bytes: total,
                    elapsed_secs: 0,
                    speed_bps: 0,
                    eta_secs: None,
                },
            );
            s.notify_ui();
        };
        let setup = async {
            match &action {
                Action::Install => argos::install(&dirs, &progress).await?,
                Action::Download(pack) => argos::install_pack(&dirs, pack, &progress).await?,
                _ => {}
            }
            argos::catalog(
                &dirs,
                matches!(action, Action::Install | Action::Refresh),
                &progress,
            )
            .await
        };
        let result = tokio::select! {
            _ = token.cancelled() => None,
            result = setup => Some(result),
        };
        let mut s = state.lock();
        if !inspect {
            s.runtime_installs.remove(JOB);
            s.runtime_cancels.remove(JOB);
        }
        if paths(&s.paths) != paths(&dirs) || (inspect && s.runtime_cancels.contains_key(JOB)) {
            s.notify_ui();
            return;
        }
        match result {
            Some(Ok(catalog)) => {
                let mut langs = std::collections::BTreeMap::new();
                for pack in &catalog.packs {
                    langs.insert(pack.from_code.clone(), pack.from_name.clone());
                    langs.insert(pack.to_code.clone(), pack.to_name.clone());
                }
                s.lang_cache.update_provider(
                    "argos",
                    langs
                        .into_iter()
                        .map(|(code, name)| st_core::LanguageEntry { code, name })
                        .collect(),
                );
                let current = format!("{}-{}", s.config.source_language, s.config.target_language);
                if !catalog.packs.iter().any(|p| p.id() == s.argos_pair) {
                    s.argos_pair = catalog
                        .packs
                        .iter()
                        .find(|p| p.id() == current)
                        .or_else(|| catalog.packs.iter().find(|p| p.installed))
                        .or_else(|| {
                            catalog.packs.iter().find(|p| {
                                p.from_code == "en" && p.to_code == s.config.target_language
                            })
                        })
                        .or_else(|| catalog.packs.first())
                        .map(Pack::id)
                        .unwrap_or_default();
                }
                s.argos_catalog = catalog;
                if matches!(action, Action::Refresh | Action::Install) {
                    let lang_cache = s.lang_cache.clone();
                    let file = s.paths.cache_dir.join("languages.json");
                    s.tokio_rt.spawn_blocking(move || {
                        if let Err(e) = lang_cache.save(&file) {
                            tracing::warn!("Could not save Argos language names: {e}");
                        }
                    });
                }
                match action {
                    Action::Download(pack) => {
                        super::select_local(
                            &mut s,
                            TranslatorTab::Argos,
                            Some((&pack.from_code, &pack.to_code)),
                            false,
                        );
                        s.set_runtime_notice(
                            InfoSeverity::Success,
                            format!("Installed {} for Argos Translate.", pack.label()),
                        );
                    }
                    Action::Install => s.set_runtime_notice(
                        InfoSeverity::Success,
                        "Argos Translate is ready. Select a language pack.",
                    ),
                    Action::Refresh => s.set_runtime_notice(
                        InfoSeverity::Success,
                        "Refreshed Argos language packs.",
                    ),
                    Action::Inspect => {}
                }
            }
            Some(Err(e)) => {
                if !inspect {
                    s.argos_loaded = None;
                }
                s.set_runtime_notice(InfoSeverity::Error, format!("Argos Translate: {e}"))
            }
            None => {
                s.argos_loaded = None;
                s.set_runtime_notice(InfoSeverity::Warning, "Cancelled Argos Translate setup.");
            }
        }
        s.notify_ui();
    });
}

fn select(s: &mut AppState, id: String, activate: bool) {
    s.argos_pair = id;
    if let Some(pack) = s
        .argos_catalog
        .packs
        .iter()
        .find(|p| p.id() == s.argos_pair)
        .cloned()
    {
        super::select_local(
            s,
            TranslatorTab::Argos,
            Some((&pack.from_code, &pack.to_code)),
            activate,
        );
    }
}

pub(super) fn render(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (ready, selected, busy, installed, total, inspect) = {
        let s = app.state.lock();
        let list = &s.argos_catalog.packs;
        (
            s.argos_catalog.ready,
            list.iter().find(|p| p.id() == s.argos_pair).cloned(),
            s.runtime_cancels.contains_key(JOB),
            list.iter().filter(|p| p.installed).count(),
            list.len(),
            s.argos_loaded.as_ref() != Some(&paths(&s.paths)),
        )
    };
    if inspect {
        run(app, Action::Inspect);
    }
    let label = selected
        .as_ref()
        .map(Pack::label)
        .unwrap_or_else(|| "Choose a language pack".into());
    let available = selected.as_ref().is_some_and(|p| p.installed);
    let install = fluent_btn(t, !ready)
        .id("argos-install")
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
        .child(if busy {
            "Cancel"
        } else if ready {
            "Repair"
        } else {
            "Install runtime"
        });
    let refresh = guarded_btn(
        t,
        "argos-refresh",
        false,
        ActionGuard::check(
            !busy,
            "Refresh the official language pack index",
            "Setup in progress",
        ),
        cx.listener(|this, _, _, cx| {
            run(this, Action::Refresh);
            cx.notify();
        }),
    )
    .child("Refresh");
    let runtime = setting_card(
        t,
        "cpu",
        "Argos Translate runtime",
        if ready {
            "Installed · CPU. Language packs work offline."
        } else {
            "Install a private Python runtime, Argos Translate and CTranslate2."
        },
        div().flex().gap(px(6.0)).child(install).child(refresh),
    )
    .locate(app, t, "argos-runtime");

    let picker = combo_trigger(t, label, false)
        .id("argos-pair")
        .w(px(245.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                if busy {
                    return;
                }
                let state = this.state.clone();
                let options: Vec<_> = {
                    let s = state.lock();
                    s.argos_catalog
                        .packs
                        .iter()
                        .map(|pack| {
                            let label = if pack.installed {
                                format!("{} · Installed", pack.label())
                            } else {
                                pack.label()
                            };
                            DropdownOption::simple(pack.id(), label, pack.id() == s.argos_pair)
                        })
                        .collect()
                };
                if options.is_empty() {
                    run(this, Action::Refresh);
                    return;
                }
                let request = DropdownRequest {
                    screen_origin: popup_anchor_below_click(win, ev.position, 320.0),
                    width: 320.0,
                    max_height: 340.0,
                    searchable: true,
                    options,
                    on_select: Arc::new({
                        let state = state.clone();
                        move |id| select(&mut state.lock(), id, false)
                    }),
                };
                DropdownPopupWindow::open(state, request, cx);
            }),
        );
    let guard = ActionGuard::check(
        ready && !busy && selected.is_some(),
        if available {
            "Use Argos for live and batch translation"
        } else {
            "Download the selected language pack"
        },
        if busy {
            "Setup in progress"
        } else if !ready {
            "Install the Argos runtime first"
        } else {
            "Refresh the language pack list"
        },
    );
    let action = guarded_btn(
        t,
        "argos-pack-action",
        true,
        guard,
        cx.listener(move |this, _, _, cx| {
            if let Some(pack) = selected.clone() {
                if available {
                    select(&mut this.state.lock(), pack.id(), true);
                } else {
                    run(this, Action::Download(pack));
                }
            }
            cx.notify();
        }),
    )
    .child(if available {
        "Use pair"
    } else {
        "Install pack"
    });
    let packs = setting_card(
        t,
        "translate",
        "Language packs",
        format!(
            "{installed} of {total} installed. Each pack translates one direction. Use pair sets the live and test languages."
        ),
        div()
            .flex()
            .gap(px(6.0))
            .items_center()
            .child(picker)
            .child(action),
    );
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(runtime)
        .child(packs)
}

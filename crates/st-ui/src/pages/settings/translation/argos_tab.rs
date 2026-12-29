mod packs;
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
    Download(Vec<Pack>),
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
    let mut s = state.lock();
    start(&mut s, state.clone(), action);
}

fn start(s: &mut AppState, state: Arc<parking_lot::Mutex<AppState>>, action: Action) {
    let inspect = matches!(action, Action::Inspect);
    let token = CancellationToken::new();
    let (rt, dirs) = {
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
        let mut failed = 0;
        let mut completed = 0;
        let result = if let Action::Download(items) = &action {
            // Keep only one archive in memory. Cancelling a download leaves completed
            // packs intact and lets the current atomic extraction finish before rescan.
            for (index, pack) in items.iter().enumerate() {
                if token.is_cancelled() {
                    break;
                }
                let step = |title: &str, bytes, total| {
                    let label = format!("[{}/{}] {title}", index + 1, items.len());
                    progress(&label, bytes, total);
                };
                match argos::install_pack_cancellable(&dirs, pack, &step, &token).await {
                    Ok(()) => completed += 1,
                    Err(_) if token.is_cancelled() => break,
                    Err(message) => {
                        failed += 1;
                        state.lock().push_runtime_log(&format!("{} failed. {message}", pack.label()));
                    }
                }
            }
            Some(argos::catalog(&dirs, false, &progress).await)
        } else {
            let setup = async {
                if matches!(action, Action::Install) {
                    argos::install(&dirs, &progress).await?;
                }
                argos::catalog(&dirs, !inspect, &progress).await
            };
            tokio::select! {
                _ = token.cancelled() => None,
                result = setup => Some(result),
            }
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
                s.argos_selected.clear();
                s.argos_page = 0;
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
                    Action::Download(items) if token.is_cancelled() => s.set_runtime_notice(
                        InfoSeverity::Warning,
                        format!("Cancelled Argos downloads. {completed} of {} installed.", items.len()),
                    ),
                    Action::Download(_) if failed > 0 => s.set_runtime_notice(
                        InfoSeverity::Error,
                        format!("Installed {completed} Argos packs. {failed} failed. See Setup log for details."),
                    ),
                    Action::Download(items) => {
                        let message = if let [pack] = items.as_slice() {
                            if s.settings_tl_tab == TranslatorTab::Argos {
                                select(&mut s, pack.id(), false);
                            }
                            format!("Installed {} for Argos Translate.", pack.label())
                        } else {
                            format!("Installed {completed} Argos language packs.")
                        };
                        s.set_runtime_notice(InfoSeverity::Success, message);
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
    use super::local_table as table;
    let (ready, busy, inspect, folder) = {
        let s = app.state.lock();
        (
            s.argos_catalog.ready,
            s.runtime_cancels.contains_key(JOB),
            s.argos_loaded.as_ref() != Some(&paths(&s.paths)),
            s.paths.runtimes_dir.join("argos"),
        )
    };
    if inspect {
        run(app, Action::Inspect);
    }
    let open = guarded_btn(
        t,
        "argos-folder",
        false,
        ActionGuard::check(
            ready,
            "Open the installed Argos runtime folder",
            "Install the runtime first",
        ),
        cx.listener(move |this, _, _, _| table::open_folder(this, folder.clone(), false)),
    )
    .debug_selector(|| "argos-folder".into())
    .child(fluent_icon("folder", 13., t.text_primary))
    .child("Open folder");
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
        div().flex().gap(px(6.0)).child(open).child(install),
    )
    .locate(app, t, "argos-runtime");

    let card = packs::render(app, t, ready, busy, refresh, cx);
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(runtime)
        .child(card)
}

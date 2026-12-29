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
                        s.argos_pair = pack.id();
                        s.argos_page = 0;
                        if s.settings_tl_tab == TranslatorTab::Argos {
                            super::select_local(
                                &mut s,
                                TranslatorTab::Argos,
                                Some((&pack.from_code, &pack.to_code)),
                                false,
                            );
                        }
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
    use super::local_table::{self as table, Catalog, PAGE_SIZE};
    let query = app
        .argos_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let (ready, busy, installed, total, inspect, mut packs, only, page, sort, active, folder) = {
        let s = app.state.lock();
        let list = &s.argos_catalog.packs;
        let active = (s.profiles.active_translator_profile_id == "argos-local")
            .then(|| format!("{}-{}", s.config.source_language, s.config.target_language));
        (
            s.argos_catalog.ready,
            s.runtime_cancels.contains_key(JOB),
            list.iter().filter(|p| p.installed).count(),
            list.len(),
            s.argos_loaded.as_ref() != Some(&paths(&s.paths)),
            list.iter()
                .filter(|p| (!s.argos_installed_only || p.installed) && matches_query(p, &query))
                .cloned()
                .collect::<Vec<_>>(),
            s.argos_installed_only,
            s.argos_page,
            s.table_sorts.get("argos-packs").copied(),
            active,
            s.paths.runtimes_dir.join("argos"),
        )
    };
    if inspect {
        run(app, Action::Inspect);
    }
    if let Some((column, asc)) = sort {
        packs.sort_by(|a, b| {
            crate::columns::apply_sort_dir(
                match column {
                    0 => crate::columns::cmp_ci(&a.from_name, &b.from_name),
                    1 => crate::columns::cmp_ci(&a.to_name, &b.to_name),
                    _ => a.installed.cmp(&b.installed),
                },
                asc,
            )
        });
    }
    let page = table::page_index(page, packs.len());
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

    let cols = app.columns.table(
        "argos-packs",
        0,
        [(0., 130.), (180., 115.), (110., 96.), (110., 100.)],
    );
    let header = table::header(t).children(crate::columns::sortable_header(
        &cols,
        "argos-packs",
        t,
        sort,
        [
            ("From", true),
            ("To", true),
            ("Status", true),
            ("Action", false),
        ],
        |s| s.argos_page = 0,
        cx,
    ));
    let mut rows = div().flex().flex_col().child(header);
    for pack in packs.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
        let id = pack.id();
        let current = pack.installed && active.as_ref() == Some(&id);
        let installed = pack.installed;
        let item = pack.clone();
        let action_id = format!("argos-action-{id}");
        let action = guarded_btn(
            t,
            SharedString::from(action_id.clone()),
            !installed,
            ActionGuard::check(
                ready && !busy,
                if installed {
                    "Use this pair for translation"
                } else {
                    "Download this language pack"
                },
                if busy {
                    "Setup in progress"
                } else {
                    "Install the runtime first"
                },
            ),
            cx.listener(move |this, _, _, cx| {
                if installed {
                    select(&mut this.state.lock(), item.id(), true);
                } else {
                    run(this, Action::Download(item.clone()));
                }
                cx.notify();
            }),
        )
        .child(if installed { "Use pair" } else { "Download" });
        rows = rows.child(
            table::row(t, current)
                .child(
                    cols.cell(0)
                        .child(format!("{} ({})", pack.from_name, pack.from_code)),
                )
                .child(
                    cols.cell(1)
                        .child(format!("{} ({})", pack.to_name, pack.to_code)),
                )
                .child(cols.cell(2).child(table::status(
                    t,
                    installed,
                    if current { "Active" } else { "Installed" },
                    "Available",
                )))
                .child(
                    div()
                        .w(cols.width(3))
                        .flex_shrink_0()
                        .debug_selector(move || action_id.clone())
                        .child(action),
                ),
        );
    }
    if packs.is_empty() {
        rows = rows.child(
            table::row(t, false)
                .text_color(t.text_muted)
                .child(if inspect {
                    "Checking installed packs…"
                } else if total == 0 && busy {
                    "Loading language packs…"
                } else if total == 0 {
                    "Click Refresh to get the language pack list."
                } else {
                    "No packs match these filters."
                }),
        );
    }
    let description = "Each pack translates in one direction. Download a pack, then choose Use pair to set the source and target.";
    let heading = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(fluent_icon("translate", 15., t.accent))
        .child(
            div()
                .flex_1()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Language packs"),
        )
        .child(badge(
            t.bg_control,
            t.text_secondary,
            format!("{installed} of {total} installed"),
        ))
        .child(refresh);
    let card = group_box(t)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(heading)
        .child(div().text_xs().text_color(t.text_muted).child(description))
        .child(Catalog::Argos.filter(app, t, only, cx))
        .child(rows.child(Catalog::Argos.pagination(t, page, packs.len(), cx)));
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(runtime)
        .child(card)
}

fn matches_query(pack: &Pack, query: &str) -> bool {
    let terms = format!("{} {} {}", pack.from_name, pack.to_name, pack.id()).to_lowercase();
    query.split_whitespace().all(|w| terms.contains(w))
}

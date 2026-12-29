use super::super::local_table::{self as table, PAGE_SIZE};
use super::*;
use crate::pages::settings::{ModelAction, confirm_model_action};
use st_core::{ModelSource, ModelSpec};
use std::collections::HashSet;

fn scan(app: &SpeechTranslateApp) -> Option<HashSet<String>> {
    let state = app.state.clone();
    let (rt, registry, scan) = {
        let mut s = state.lock();
        if let Some((root, ready)) = &s.nmt_files
            && root == &s.paths.models_dir
        {
            return ready.clone();
        }
        s.nmt_files = Some((s.paths.models_dir.clone(), None));
        s.nmt_scan += 1;
        (s.tokio_rt.clone(), s.registry.clone(), s.nmt_scan)
    };
    rt.spawn_blocking(move || {
        let ids = registry
            .nmt_specs()
            .filter(|m| nmt::missing_file(&nmt::directory(registry.models_dir(), m)).is_none())
            .map(|m| m.id.clone())
            .collect();
        let mut s = state.lock();
        if s.nmt_scan == scan
            && let Some((_, ready)) = &mut s.nmt_files
        {
            *ready = Some(ids);
            s.notify_ui();
        }
    });
    None
}

pub(super) fn refresh(app: &SpeechTranslateApp, force: bool) {
    let state = app.state.clone();
    let (rt, dir, proxy) = {
        let mut s = state.lock();
        s.nmt_files = None;
        s.nmt_page = 0;
        if !app.catalog_online || !s.catalog_loading.insert("nmt".into()) {
            return;
        }
        (
            s.tokio_rt.clone(),
            s.paths.cache_dir.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
        )
    };
    rt.spawn(async move {
        let result = if !force && let Some(cached) = nmt::Listing::recent(&dir).await {
            Ok(cached)
        } else {
            nmt::Listing::refresh(&dir, proxy).await
        };
        let mut s = state.lock();
        s.catalog_loading.remove("nmt");
        if s.paths.cache_dir == dir {
            match result {
                Ok(listing) => {
                    listing.apply(&mut s.registry);
                    s.catalog_status.insert(
                        "nmt".into(),
                        format!(
                            "Local cache · {}",
                            crate::pages::settings::speech_asr::catalog_date(listing.timestamp)
                        ),
                    );
                    s.nmt_files = None;
                    if force {
                        let count = s.registry.nmt_specs().count();
                        s.set_notice(
                            InfoSeverity::Success,
                            format!("Refreshed {count} offline translation models."),
                        );
                    }
                }
                Err(e) if force => s.set_notice(InfoSeverity::Warning, e),
                Err(_) => {
                    s.catalog_status
                        .insert("nmt".into(), "Offline · saved models".into());
                }
            }
        }
        s.notify_ui();
    });
}

fn add(app: &mut SpeechTranslateApp, cx: &mut Context<SpeechTranslateApp>) {
    app.settings_dialog_scroll = ScrollHandle::new();
    for input in [
        &app.custom_model_url_input,
        &app.custom_model_name_input,
        &app.custom_model_file_input,
        &app.custom_model_docs_input,
        &app.custom_model_notes_input,
    ] {
        input.update(cx, |i, cx| i.set_value("", cx));
    }
    let mut s = app.state.lock();
    let template = selected(&s)
        .map(|p| p.nmt_settings(&s.config.nmt_offline))
        .and_then(|cfg| s.registry.spec(&cfg.model_id))
        .map(nmt::template)
        .unwrap_or(nmt::NLLB)
        .to_owned();
    s.model_template = template;
    s.custom_model_target_tts = None;
    s.editing_custom_model_id = None;
    s.custom_model_fetch_status.clear();
    s.custom_model_modal_open = true;
    drop(s);
    cx.notify();
}

fn bind(s: &mut AppState, id: &str) {
    update_options(s, |cfg| cfg.model_id = id.into());
    if s.profiles.active_translator_profile_id == s.settings_selected_tl_profile_id {
        s.apply_active_nmt_pair();
    }
    sync_tester(s, false);
}

fn direction(spec: &ModelSpec) -> String {
    match nmt::pair(spec) {
        Some((a, b)) => format!("{a} → {b}"),
        None => "Multilingual".into(),
    }
}

fn actions(
    t: FluentTheme,
    spec: &ModelSpec,
    ready: Option<bool>,
    busy: bool,
    selected: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let custom = spec.is_user_defined;
    let local = matches!(spec.source, ModelSource::LocalPath { .. });
    let id = spec.id.clone();
    let use_id = format!("nmt-select-{id}");
    let pick = fluent_btn(t, false)
        .id(SharedString::from(use_id.clone()))
        .debug_selector(move || use_id.clone())
        .on_click(cx.listener(move |this, _, _, cx| {
            bind(&mut this.state.lock(), &id);
            cx.notify();
        }))
        .child(if selected { "Selected" } else { "Select" });
    let mut buttons = div().flex().items_center().gap(px(5.)).child(pick);
    if !local {
        let id = spec.id.clone();
        let action = guarded_btn(
            t,
            SharedString::from(format!("nmt-manage-{id}")),
            !busy && ready == Some(false),
            ActionGuard::check(
                ready.is_some() || busy,
                "Manage downloaded model files",
                "Checking files",
            ),
            cx.listener(move |this, _, _, cx| {
                if busy {
                    if let Some(c) = this.state.lock().download_cancels.get(&id) {
                        c.cancel();
                    }
                } else {
                    confirm_model_action(
                        this,
                        &id,
                        if ready == Some(true) {
                            ModelAction::DeleteWeights
                        } else {
                            ModelAction::Download
                        },
                    );
                }
                cx.notify();
            }),
        )
        .child(if busy {
            "Cancel"
        } else if ready == Some(true) {
            "Delete"
        } else {
            "Download"
        });
        buttons = buttons.child(action);
    }
    if custom {
        let id = spec.id.clone();
        buttons = buttons.child(
            guarded_btn(
                t,
                SharedString::from(format!("nmt-remove-{id}")),
                false,
                ActionGuard::check(
                    !busy,
                    "Remove this custom entry",
                    "Wait for the download to finish",
                ),
                cx.listener(move |this, _, _, cx| {
                    confirm_model_action(this, &id, ModelAction::RemoveCustom);
                    cx.notify();
                }),
            )
            .px(px(6.))
            .child(fluent_icon("trash", 13., t.text_primary)),
        );
    }
    buttons
}

pub(super) fn render(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cfg: &NmtOfflineSettings,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Div, bool) {
    let installed = scan(app);
    let is_ready = |spec: &ModelSpec| installed.as_ref().is_some_and(|ids| ids.contains(&spec.id));
    let query = app.nmt_search_input.read(cx).value().trim().to_lowercase();
    let (all, page, only, sort, busy, refreshing, root, catalog, language) = {
        let s = app.state.lock();
        (
            s.registry.nmt_specs().cloned().collect::<Vec<_>>(),
            s.nmt_page,
            s.nmt_installed_only,
            s.table_sorts.get("nmt-models").copied(),
            s.download_cancels.keys().cloned().collect::<HashSet<_>>(),
            s.catalog_loading.contains("nmt"),
            s.paths.models_dir.clone(),
            s.catalog_status.get("nmt").cloned(),
            s.nmt_language.clone(),
        )
    };
    let selected = all.iter().find(|m| m.id == cfg.model_id);
    let ready = selected.is_some_and(is_ready);
    let multilingual = st_core::lang_cache::nmt_default_languages();
    let mut languages = std::collections::BTreeMap::new();
    for model in &all {
        if let Some((a, b)) = nmt::pair(model) {
            for code in [a, b] {
                languages.insert(code.to_string(), code.to_string());
            }
        }
    }
    for lang in st_core::lang_cache::builtin_languages()
        .into_iter()
        .chain(multilingual.iter().cloned())
    {
        if languages.contains_key(&lang.code) || multilingual.iter().any(|l| l.code == lang.code) {
            languages.insert(lang.code, lang.name);
        }
    }
    let mut models = all
        .iter()
        .filter(|m| !only || is_ready(m))
        .filter(|m| {
            language.is_empty()
                || nmt::pair(m).map_or_else(
                    || multilingual.iter().any(|l| l.code == language),
                    |(a, b)| a == language || b == language,
                )
        })
        .filter(|m| {
            let source = match &m.source {
                ModelSource::HuggingFace { repo_id, .. } => repo_id.as_str(),
                _ => "",
            };
            let text =
                format!("{} {} {} {}", m.id, m.display_name, direction(m), source).to_lowercase();
            query.split_whitespace().all(|q| text.contains(q))
        })
        .collect::<Vec<_>>();
    if let Some((col, asc)) = sort {
        models.sort_by(|a, b| {
            crate::columns::apply_sort_dir(
                match col {
                    0 => crate::columns::cmp_ci(&a.display_name, &b.display_name),
                    1 => direction(a).cmp(&direction(b)),
                    2 => a.size_mb.cmp(&b.size_mb),
                    _ => is_ready(a).cmp(&is_ready(b)),
                },
                asc,
            )
        });
    }
    let page = table::page_index(page, models.len());
    let cols = app.columns.table(
        "nmt-models",
        0,
        [
            (0., 125.),
            (94., 75.),
            (66., 55.),
            (108., 85.),
            (222., 190.),
        ],
    );
    let header = table::header(t).children(crate::columns::sortable_header(
        &cols,
        "nmt-models",
        t,
        sort,
        [
            ("Model", true),
            ("Languages", true),
            ("Size", true),
            ("Status", true),
            ("Actions", false),
        ],
        |s| s.nmt_page = 0,
        cx,
    ));
    let mut rows = div().flex().flex_col().child(header);
    for spec in models.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
        let bound = cfg.model_id == spec.id;
        let downloading = busy.contains(&spec.id);
        let available = installed.as_ref().map(|_| is_ready(spec));
        let status = if downloading {
            "Downloading"
        } else if available.is_none() {
            "Checking…"
        } else if matches!(spec.source, ModelSource::LocalPath { .. }) {
            "Missing"
        } else {
            "Available"
        };
        let size = if spec.size_mb == 0 {
            "—".into()
        } else {
            format!("{} MB", spec.size_mb)
        };
        let language = if nmt::pair(spec).is_none() {
            let name = spec.display_name.clone();
            div()
                .id(SharedString::from(format!("nmt-langs-{}", spec.id)))
                .text_color(t.accent)
                .cursor_pointer()
                .child("Multilingual")
                .on_click(cx.listener(move |this, _, _, cx| {
                    crate::app_view::open_model_languages_modal(
                        this,
                        name.clone(),
                        "Offline NMT · App languages".into(),
                        st_core::lang_cache::nmt_default_languages(),
                        cx,
                    );
                }))
                .into_any_element()
        } else {
            div().child(direction(spec)).into_any_element()
        };
        let name = spec
            .display_name
            .trim_end_matches(" (ONNX INT8)")
            .to_owned();
        let mut title = div()
            .flex()
            .flex_col()
            .min_w(px(0.))
            .child(div().truncate().child(name));
        if let ModelSource::HuggingFace { repo_id, .. } = &spec.source {
            let url = format!("https://huggingface.co/{repo_id}");
            title = title.child(
                div()
                    .id(SharedString::from(format!("nmt-source-{}", spec.id)))
                    .text_size(px(11.))
                    .truncate()
                    .text_color(t.accent)
                    .cursor_pointer()
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .child(repo_id.clone()),
            );
        }
        rows = rows.child(
            table::row(t, bound)
                .child(cols.cell(0).child(title))
                .child(cols.cell(1).child(language))
                .child(cols.cell(2).child(size))
                .child(cols.cell(3).child(table::status(
                    t,
                    available == Some(true),
                    "Installed",
                    status,
                )))
                .child(div().w(cols.width(4)).flex_shrink_0().child(actions(
                    t,
                    spec,
                    available,
                    downloading,
                    bound,
                    cx,
                ))),
        );
    }
    if models.is_empty() {
        rows = rows.child(table::row(t, false).child("No models match these filters."));
    }
    let selected_label = selected.map_or("Choose a model", |m| m.display_name.as_str());
    let opts = all
        .iter()
        .map(|m| DropdownOption::simple(m.id.clone(), m.display_name.clone(), m.id == cfg.model_id))
        .collect::<Vec<_>>();
    let picker = combo_trigger(t, selected_label.to_string(), false)
        .id("nmt-model-cb")
        .flex_1()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 330.),
                        width: 330.,
                        max_height: 300.,
                        searchable: true,
                        options: opts.clone(),
                        on_select: Arc::new(move |id| bind(&mut state.lock(), &id)),
                    },
                    cx,
                );
            }),
        );
    let path = selected
        .filter(|_| ready)
        .map_or_else(|| root.join("nmt"), |m| nmt::directory(&root, m));
    let folder = fluent_btn(t, false)
        .id("nmt-open-dir")
        .on_click(cx.listener(move |this, _, _, _| table::open_folder(this, path.clone(), !ready)))
        .child(fluent_icon("folder", 13., t.text_primary))
        .child("Open folder");
    let refresh_btn = guarded_btn(
        t,
        "nmt-refresh",
        false,
        ActionGuard::check(
            !refreshing,
            "Recheck downloaded files and cache compatible Opus-MT, M2M-100 and NLLB exports from Hugging Face",
            "Refreshing models",
        ),
        cx.listener(|this, _, _, cx| {
            refresh(this,true);
            cx.notify();
        }),
    )
    .child(fluent_icon("refresh", 12., t.text_primary))
    .child(if refreshing {
        "Refreshing…"
    } else {
        "Refresh"
    });
    let add_btn = fluent_btn(t, true)
        .id("nmt-add-custom")
        .debug_selector(|| "nmt-add-custom".into())
        .on_click(cx.listener(|this, _, _, cx| add(this, cx)))
        .child(fluent_icon("plus", 12., t.accent_text))
        .child("Import model");
    let heading = div()
        .flex()
        .gap(px(6.))
        .items_center()
        .child(fluent_icon("download", 15., t.accent))
        .child(
            div()
                .flex_1()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Models & Weights"),
        )
        .child(refresh_btn)
        .child(add_btn);
    let summary = if refreshing {
        "Checking Hugging Face…".to_owned()
    } else if let Some(checked) = catalog {
        checked
    } else {
        "Built-in and local models · Refresh to discover Hugging Face exports".to_owned()
    };
    let card = group_box(t)
        .locate(app, t, "local-nmt-model")
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(heading)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().text_xs().child("Profile model"))
                .child(picker)
                .child(folder),
        )
        .child(table::nmt_filter(app, t, only, languages, language, cx))
        .child(div().flex().justify_between().gap(px(8.)).text_xs().text_color(t.text_muted)
            .child(summary).child(format!("{} of {} models",models.len(),all.len())))
        .child(div().text_xs().text_color(t.text_secondary).child("Split ONNX INT8 exports only. Click a repository to check its model card and license before downloading."))
        .child(rows.child(table::nmt_pagination(t, page, models.len(), cx)));
    (card, ready)
}

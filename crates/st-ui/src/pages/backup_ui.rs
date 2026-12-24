//! Portable Settings Backup & Selective Import view (plus SQLite database integrity check).
use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::backup::{
    BackupSection, BackupSource, BackupTarget, SettingsBackup, apply_backup, available_sections,
    export_backup,
};
use std::collections::BTreeSet;
use std::path::PathBuf;

pub struct BackupUiState {
    pub export_selected: BTreeSet<BackupSection>,
    pub export_include_creds: bool,
    pub loaded_path: Option<PathBuf>,
    pub loaded_backup: Option<SettingsBackup>,
    pub import_selected: BTreeSet<BackupSection>,
    pub import_include_creds: bool,
    pub status_msg: String,
    pub status_ok: bool,
    pub db_check_msg: String,
}

impl Default for BackupUiState {
    fn default() -> Self {
        Self {
            export_selected: BackupSection::ALL.into_iter().collect(),
            export_include_creds: false,
            loaded_path: None,
            loaded_backup: None,
            import_selected: BTreeSet::new(),
            import_include_creds: false,
            status_msg: String::new(),
            status_ok: true,
            db_check_msg: String::new(),
        }
    }
}

fn section_grid(
    t: FluentTheme,
    prefix: &'static str,
    selected: &BTreeSet<BackupSection>,
    enabled_set: Option<&BTreeSet<BackupSection>>,
    on_toggle: impl FnMut(BackupSection, &mut Context<SpeechTranslateApp>) + 'static,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    // Wait: split closure cleanly per row using Rc<RefCell<...>> so each checkbox owns a handler.
    let cb_ref = std::rc::Rc::new(std::cell::RefCell::new(on_toggle));
    let left_col = [
        BackupSection::GeneralAppearance,
        BackupSection::TranscriptionFilters,
        BackupSection::TranslationProxy,
        BackupSection::HotkeysCustomTasks,
    ];
    let right_col = [
        BackupSection::AudioVad,
        BackupSection::SpeechAsrOverrides,
        BackupSection::TtsSound,
        BackupSection::OverlaysToolbarIpc,
    ];
    let make_col = |items: &[BackupSection], cx: &mut Context<SpeechTranslateApp>| {
        let mut col = div()
            .flex_1()
            .min_w(px(240.0))
            .flex()
            .flex_col()
            .gap(px(10.0));
        for &sec in items {
            let allowed = enabled_set.is_none_or(|set| set.contains(&sec));
            let checked = allowed && selected.contains(&sec);
            let cb = cb_ref.clone();
            let row = div()
                .id(SharedString::from(format!("{prefix}-{}", sec.id())))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .when(allowed, |d| {
                    d.cursor_pointer()
                        .on_click(cx.listener(move |_, _, _, cx| (cb.borrow_mut())(sec, cx)))
                })
                .when(!allowed, |d| d.opacity(0.45))
                .child(fluent_checkbox(t, checked, sec.label()))
                .child(
                    div()
                        .pl(px(24.0))
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(sec.description()),
                );
            col = col.child(row);
        }
        col
    };
    let left = make_col(&left_col, cx);
    let right = make_col(&right_col, cx);
    div()
        .flex()
        .flex_wrap()
        .gap(px(16.0))
        .child(left)
        .child(right)
}

pub fn render_backup_import_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        export_selected,
        export_creds,
        loaded_path,
        loaded_backup,
        import_selected,
        import_creds,
        status_msg,
        status_ok,
        db_check_msg,
        db_path,
        db_size_bytes,
        db_ok,
        counts,
    ) = {
        let s = app.state.lock();
        let db_file = s.paths.db_file();
        let db_size = std::fs::metadata(&db_file).map(|m| m.len()).unwrap_or(0);
        let counts = (
            s.profiles.asr_profiles.len(),
            s.profiles.translator_profiles.len(),
            s.profiles.tts_profiles.len(),
            s.config.shortcuts.entries.len(),
            s.custom_tasks.len(),
            s.media_projects.len(),
            s.history.len(),
        );
        (
            s.backup_ui.export_selected.clone(),
            s.backup_ui.export_include_creds,
            s.backup_ui.loaded_path.clone(),
            s.backup_ui.loaded_backup.clone(),
            s.backup_ui.import_selected.clone(),
            s.backup_ui.import_include_creds,
            s.backup_ui.status_msg.clone(),
            s.backup_ui.status_ok,
            s.backup_ui.db_check_msg.clone(),
            db_file,
            db_size,
            s.db.is_some(),
            counts,
        )
    };

    let available: Option<BTreeSet<BackupSection>> = loaded_backup
        .as_ref()
        .map(|b| available_sections(b).into_iter().collect());
    let has_loaded = loaded_backup.is_some();
    let file_has_creds = loaded_backup
        .as_ref()
        .is_some_and(|b| b.includes_credentials);
    let can_export = !export_selected.is_empty();
    let can_import = has_loaded && !import_selected.is_empty();

    let export_state = app.state.clone();
    let import_state = app.state.clone();
    let base_dir_open = app.state.lock().paths.base_dir.clone();

    let import_subtitle = match (&loaded_path, &loaded_backup) {
        (Some(path), Some(b)) => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            let when = chrono::DateTime::parse_from_rfc3339(&b.exported_at)
                .ok()
                .map(|d| {
                    d.with_timezone(&chrono::Local)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|| b.exported_at.clone());
            let creds = if b.includes_credentials {
                "contains credentials"
            } else {
                "no credentials"
            };
            format!(
                "Loaded: {name} · v{} · Schema v{} · {when} ({creds})",
                b.app_version, b.schema_version
            )
        }
        _ => "No backup file loaded yet. Load a JSON file to choose which sections to restore."
            .into(),
    };

    let (asr_n, tl_n, tts_n, hk_n, task_n, proj_n, hist_n) = counts;

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Card 1: Export Settings
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Export Settings"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    fluent_btn(t, false)
                                        .id("bkp-exp-all")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().backup_ui.export_selected =
                                                BackupSection::ALL.into_iter().collect();
                                            cx.notify();
                                        }))
                                        .child("Select All"),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("bkp-exp-none")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().backup_ui.export_selected.clear();
                                            cx.notify();
                                        }))
                                        .child("Select None"),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("Choose which sections to export to a portable JSON backup file."),
                )
                .child(section_grid(
                    t,
                    "bkp-exp",
                    &export_selected,
                    None,
                    {
                        let st = app.state.clone();
                        move |sec, cx| {
                            {
                                let mut s = st.lock();
                                if !s.backup_ui.export_selected.remove(&sec) {
                                    s.backup_ui.export_selected.insert(sec);
                                }
                            }
                            cx.notify();
                        }
                    },
                    cx,
                ))
                .child(
                    div()
                        .id("bkp-exp-creds")
                        .cursor_pointer()
                        .pt(px(2.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.backup_ui.export_include_creds = !s.backup_ui.export_include_creds;
                            drop(s);
                            cx.notify();
                        }))
                        .child(fluent_checkbox(
                            t,
                            export_creds,
                            "Include API keys & credentials (off by default for safety)",
                        )),
                )
                .child(
                    div()
                        .pt(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            guarded_btn(
                                t,
                                "bkp-export-btn",
                                true,
                                ActionGuard::check(
                                    can_export,
                                    "Export selected settings sections to a JSON backup file",
                                    "Select at least one section to export",
                                ),
                                cx.listener(move |_, _, _, _| {
                                    let st = export_state.clone();
                                    let (payload, default_name) = {
                                        let s = st.lock();
                                        let chosen: Vec<BackupSection> =
                                            s.backup_ui.export_selected.iter().copied().collect();
                                        let src = BackupSource {
                                            app_version: crate::VERSION,
                                            config: &s.config,
                                            profiles: &s.profiles,
                                            hallucination_packs: &s.hallucination_packs,
                                            overlay_toolbar: &s.overlay_toolbar,
                                            custom_tasks: &s.custom_tasks,
                                        };
                                        let backup = export_backup(
                                            &src,
                                            &chosen,
                                            s.backup_ui.export_include_creds,
                                        );
                                        let date = chrono::Local::now().format("%Y%m%d-%H%M%S");
                                        (
                                            serde_json::to_vec_pretty(&backup),
                                            format!("speech-translate-backup-{date}.json"),
                                        )
                                    };
                                    let Ok(bytes) = payload else {
                                        st.lock().set_notice(
                                            InfoSeverity::Error,
                                            "Could not serialize backup settings.",
                                        );
                                        return;
                                    };
                                    std::thread::spawn(move || {
                                        let Some(dest) = rfd::FileDialog::new()
                                            .set_title("Export Speech Translate Settings Backup")
                                            .set_file_name(&default_name)
                                            .add_filter("JSON Backup", &["json"])
                                            .save_file()
                                        else {
                                            return;
                                        };
                                        let mut s = st.lock();
                                        match std::fs::write(&dest, bytes) {
                                            Ok(()) => {
                                                let msg = format!(
                                                    "Exported settings backup to {}",
                                                    dest.display()
                                                );
                                                s.backup_ui.status_ok = true;
                                                s.backup_ui.status_msg = msg.clone();
                                                s.set_notice(InfoSeverity::Success, msg);
                                            }
                                            Err(err) => {
                                                let msg = format!("Export failed: {err}");
                                                s.backup_ui.status_ok = false;
                                                s.backup_ui.status_msg = msg.clone();
                                                s.set_notice(InfoSeverity::Error, msg);
                                            }
                                        }
                                    });
                                }),
                            )
                            .h(px(30.0))
                            .px(px(14.0))
                            .child(fluent_icon("save", 13.0, t.accent_text))
                            .child("Export Selected to JSON..."),
                        ),
                ),
        )
        // Card 2: Import Settings
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Import Settings"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("bkp-load-btn")
                                .h(px(28.0))
                                .px(px(12.0))
                                .on_click(cx.listener(move |_, _, _, _| {
                                    let st = import_state.clone();
                                    std::thread::spawn(move || {
                                        let Some(path) = rfd::FileDialog::new()
                                            .set_title("Load Speech Translate Settings Backup")
                                            .add_filter("JSON Backup", &["json"])
                                            .pick_file()
                                        else {
                                            return;
                                        };
                                        let parsed = std::fs::read_to_string(&path)
                                            .map_err(|e| format!("Could not read file: {e}"))
                                            .and_then(|raw| {
                                                serde_json::from_str::<SettingsBackup>(&raw)
                                                    .map_err(|e| {
                                                        format!("Invalid backup JSON: {e}")
                                                    })
                                            });
                                        let mut s = st.lock();
                                        match parsed {
                                            Ok(backup) => {
                                                let present = available_sections(&backup);
                                                if present.is_empty() {
                                                    let msg = "No compatible settings sections found in this file.";
                                                    s.backup_ui.status_ok = false;
                                                    s.backup_ui.status_msg = msg.into();
                                                    s.set_notice(InfoSeverity::Warning, msg);
                                                    return;
                                                }
                                                s.backup_ui.loaded_path = Some(path);
                                                s.backup_ui.import_selected =
                                                    present.into_iter().collect();
                                                s.backup_ui.import_include_creds = false;
                                                s.backup_ui.status_ok = true;
                                                s.backup_ui.status_msg = format!(
                                                    "Loaded backup ({} section(s) available).",
                                                    s.backup_ui.import_selected.len()
                                                );
                                                s.backup_ui.loaded_backup = Some(backup);
                                                s.notify_ui();
                                            }
                                            Err(err) => {
                                                s.backup_ui.status_ok = false;
                                                s.backup_ui.status_msg = err.clone();
                                                s.set_notice(InfoSeverity::Error, err);
                                            }
                                        }
                                    });
                                }))
                                .child(fluent_icon("folder", 13.0, t.text_primary))
                                .child("Load Backup File..."),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(import_subtitle),
                )
                .child(section_grid(
                    t,
                    "bkp-imp",
                    &import_selected,
                    Some(available.as_ref().unwrap_or(&BTreeSet::new())),
                    {
                        let st = app.state.clone();
                        move |sec, cx| {
                            {
                                let mut s = st.lock();
                                if s.backup_ui
                                    .loaded_backup
                                    .as_ref()
                                    .is_some_and(|b| b.sections.contains_key(sec.id()))
                                    && !s.backup_ui.import_selected.remove(&sec)
                                {
                                    s.backup_ui.import_selected.insert(sec);
                                }
                            }
                            cx.notify();
                        }
                    },
                    cx,
                ))
                .child(
                    div()
                        .id("bkp-imp-creds")
                        .pt(px(2.0))
                        .when(file_has_creds, |d| {
                            d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.backup_ui.import_include_creds =
                                    !s.backup_ui.import_include_creds;
                                drop(s);
                                cx.notify();
                            }))
                        })
                        .when(!file_has_creds, |d| d.opacity(0.45))
                        .child(fluent_checkbox(
                            t,
                            file_has_creds && import_creds,
                            "Also import API keys & credentials (if present in file)",
                        )),
                )
                .child(
                    div()
                        .pt(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            guarded_btn(
                                t,
                                "bkp-import-btn",
                                can_import,
                                ActionGuard::check(
                                    can_import,
                                    "Restore selected sections from the loaded backup file",
                                    if has_loaded {
                                        "Select at least one section to restore"
                                    } else {
                                        "Load a JSON backup file first"
                                    },
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let count = {
                                        let mut s = this.state.lock();
                                        let Some(backup) = s.backup_ui.loaded_backup.clone() else {
                                            return;
                                        };
                                        let chosen: Vec<BackupSection> =
                                            s.backup_ui.import_selected.iter().copied().collect();
                                        let include_creds = s.backup_ui.import_include_creds;
                                        let app_state = &mut *s;
                                        let mut target = BackupTarget {
                                            config: &mut app_state.config,
                                            profiles: &mut app_state.profiles,
                                            hallucination_packs: &mut app_state.hallucination_packs,
                                            overlay_toolbar: &mut app_state.overlay_toolbar,
                                            custom_tasks: &mut app_state.custom_tasks,
                                        };
                                        let applied = apply_backup(
                                            &backup,
                                            &mut target,
                                            &chosen,
                                            include_creds,
                                        );
                                        s.refresh_runtime_packs();
                                        s.ensure_source_language();
                                        s.save_all();
                                        let msg = format!(
                                            "Restored {applied} settings section(s) from backup."
                                        );
                                        s.backup_ui.status_ok = true;
                                        s.backup_ui.status_msg = msg.clone();
                                        s.set_notice(InfoSeverity::Success, msg);
                                        applied
                                    };
                                    if count > 0 {
                                        this.load_selected_settings_profiles_into_inputs(cx);
                                    }
                                    cx.notify();
                                }),
                            )
                            .h(px(30.0))
                            .px(px(14.0))
                            .child(fluent_icon(
                                "download",
                                13.0,
                                if can_import {
                                    t.accent_text
                                } else {
                                    t.text_muted
                                },
                            ))
                            .child("Import Selected Categories"),
                        )
                        .when(!status_msg.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(if status_ok { t.success } else { t.danger })
                                    .child(status_msg),
                            )
                        }),
                ),
        )
        // Card 3: Database & Storage
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Database & Storage"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(format!(
                            "Mode: {} · {} ({:.1} KB)",
                            if db_ok {
                                format!(
                                    "SQLite Database (Schema v{})",
                                    st_core::db::DB_SCHEMA_VERSION
                                )
                            } else {
                                "JSON Fallback".into()
                            },
                            db_path.display(),
                            db_size_bytes as f64 / 1024.0
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(format!(
                            "ASR Profiles: {asr_n} · Translator Profiles: {tl_n} · TTS Profiles: {tts_n} · Hotkeys: {hk_n} · Custom Tasks: {task_n} · Projects: {proj_n} · History: {hist_n}"
                        )),
                )
                .child(
                    div()
                        .pt(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            guarded_btn(
                                t,
                                "bkp-verify-db",
                                false,
                                ActionGuard::check(
                                    db_ok,
                                    "Run SQLite PRAGMA integrity_check",
                                    "Database is running in JSON fallback mode",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let result = s
                                        .db
                                        .as_ref()
                                        .map(|db| db.integrity_check())
                                        .transpose();
                                    match result {
                                        Ok(Some(res)) if res.eq_ignore_ascii_case("ok") => {
                                            let msg = "Database integrity check passed (OK).";
                                            s.backup_ui.db_check_msg = msg.into();
                                            s.set_notice(InfoSeverity::Success, msg);
                                        }
                                        Ok(Some(other)) => {
                                            let msg = format!("Integrity check reported: {other}");
                                            s.backup_ui.db_check_msg = msg.clone();
                                            s.set_notice(InfoSeverity::Warning, msg);
                                        }
                                        Ok(None) => {}
                                        Err(err) => {
                                            let msg = format!("Integrity check failed: {err}");
                                            s.backup_ui.db_check_msg = msg.clone();
                                            s.set_notice(InfoSeverity::Error, msg);
                                        }
                                    }
                                    drop(s);
                                    cx.notify();
                                }),
                            )
                            .h(px(28.0))
                            .px(px(12.0))
                            .child(fluent_icon("storage", 13.0, t.text_primary))
                            .child("Verify Integrity"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("bkp-open-data")
                                .h(px(28.0))
                                .px(px(12.0))
                                .on_click(move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&base_dir_open);
                                    let _ = open::that(&base_dir_open);
                                })
                                .child(fluent_icon("folder", 13.0, t.text_primary))
                                .child("Open Data Folder"),
                        )
                        .when(!db_check_msg.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(if db_check_msg.contains("OK") {
                                        t.success
                                    } else {
                                        t.warning
                                    })
                                    .child(db_check_msg),
                            )
                        }),
                ),
        )
}

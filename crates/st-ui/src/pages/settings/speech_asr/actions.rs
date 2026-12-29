use crate::app_view::SpeechTranslateApp;
use crate::state::InfoSeverity;
use gpui::*;
use st_core::{AsrBackendTab, ModelSource};
use st_models::{DownloadEvent, ModelDownloader};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

pub(crate) fn read_cached_listings(app: &SpeechTranslateApp) {
    let state = app.state.clone();
    let (dir, rt) = {
        let s = state.lock();
        (s.paths.cache_dir.clone(), s.tokio_rt.clone())
    };
    rt.spawn(async move {
        let (root, ids) = {
            let s = state.lock();
            (
                s.paths.models_dir.clone(),
                s.profiles
                    .translator_profiles
                    .iter()
                    .filter(|p| p.tab == st_core::TranslatorTab::OfflineOnnxNmt)
                    .map(|p| p.nmt_settings(&s.config.nmt_offline).model_id)
                    .collect(),
            )
        };
        let listing = st_models::nmt::Listing::restore(&dir, &root, ids).await;
        {
            let mut s = state.lock();
            if s.paths.cache_dir == dir {
                listing.apply(&mut s.registry);
                if listing.timestamp > 0 {
                    s.catalog_status.entry("nmt".into()).or_insert_with(|| {
                        format!("Local cache · {}", catalog_date(listing.timestamp))
                    });
                }
                s.nmt_files = None;
                s.notify_ui();
            }
        }
        for tab in [AsrBackendTab::WhisperCpp, AsrBackendTab::OnnxLocal]
            .into_iter()
            .chain(AsrBackendTab::SPEECH_ENGINES)
        {
            let path = st_models::listing::file(&dir, tab);
            if let Ok(bytes) = tokio::fs::read(path).await
                && let Ok(listing) = serde_json::from_slice::<st_models::listing::Listing>(&bytes)
            {
                let mut s = state.lock();
                if s.paths.cache_dir != dir {
                    return;
                }
                if !s.catalog_status.contains_key(tab.default_model())
                    && !s.catalog_loading.contains(tab.default_model())
                {
                    listing.apply(&mut s.registry, tab);
                    s.catalog_status
                        .insert(tab.default_model().into(), catalog_date(listing.timestamp));
                    s.notify_ui();
                }
            }
        }
    });
}

pub(in crate::pages::settings) fn catalog_date(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|d| {
            format!(
                "Checked {}",
                d.with_timezone(&chrono::Local).format("%b %d · %H:%M")
            )
        })
        .unwrap_or_else(|| "Cached".into())
}

pub(crate) fn refresh_listing(app: &SpeechTranslateApp, tab: AsrBackendTab, force: bool) {
    if !app.catalog_online || tab == AsrBackendTab::CloudOpenAi {
        return;
    }
    let state = app.state.clone();
    let key = tab.default_model();
    let (dir, rt, reg, proxy) = {
        let mut s = state.lock();
        if !s.catalog_loading.insert(key.into()) {
            return;
        }
        (
            s.paths.cache_dir.clone(),
            s.tokio_rt.clone(),
            s.registry.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
        )
    };
    rt.spawn(async move {
        use st_models::listing::{self, Listing};
        let path = listing::file(&dir, tab);
        let old = tokio::fs::read(&path)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Listing>(&bytes).ok());
        let fresh = old.as_ref().is_some_and(|cache| {
            (0..86400).contains(&(chrono::Utc::now().timestamp() - cache.timestamp))
        });
        let mut warning = None;
        let current = if fresh && !force {
            old
        } else {
            match listing::refresh(&reg, tab, proxy).await {
                Ok(mut data) => {
                    if let Some(old) = old {
                        data.merge_previous(old);
                    }
                    let tmp = path.with_extension("tmp");
                    let saved = if let Ok(bytes) = serde_json::to_vec(&data) {
                        tokio::fs::create_dir_all(&dir).await.is_ok()
                            && tokio::fs::write(&tmp, bytes).await.is_ok()
                            && crate::model_languages::replace_cache_file(tmp, path)
                                .await
                                .is_ok()
                    } else {
                        false
                    };
                    if !saved {
                        warning = Some("Updated for this session only".to_string());
                    }
                    Some(data)
                }
                Err(_) => {
                    warning = Some(if old.is_some() {
                        "Offline · cached list".into()
                    } else {
                        "Offline · built-in list".into()
                    });
                    old
                }
            }
        };
        let mut s = state.lock();
        s.catalog_loading.remove(key);
        if s.paths.cache_dir != dir {
            return;
        }
        if let Some(listing) = current {
            listing.apply(&mut s.registry, tab);
            s.catalog_status
                .insert(key.to_string(), catalog_date(listing.timestamp));
        }
        if let Some(msg) = warning {
            s.catalog_status.insert(key.to_string(), msg);
        }
        s.notify_ui();
    });
}

pub(in crate::pages) fn switch_asr_tab(
    app: &mut SpeechTranslateApp,
    tab: AsrBackendTab,
    cx: &mut Context<SpeechTranslateApp>,
) {
    show_tab(app, tab, None, cx);
}

impl SpeechTranslateApp {
    pub fn select_ready_asr_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        let tab = {
            let mut s = self.state.lock();
            let Some(profile) = s.ready_asr_profiles().into_iter().find(|p| p.id == id) else {
                return;
            };
            if s.profiles.set_active_asr(id).is_err() {
                return;
            }
            s.runtime_asr_overrides.clear();
            s.ensure_source_language();
            s.save_all();
            profile.backend
        };
        show_tab(self, tab, Some(id), cx);
    }
}

fn show_tab(
    app: &mut SpeechTranslateApp,
    tab: AsrBackendTab,
    selected: Option<&str>,
    cx: &mut Context<SpeechTranslateApp>,
) {
    app.settings_scroll_handle.set_offset(point(px(0.), px(0.)));
    refresh_listing(app, tab, false);
    app.model_search_input
        .update(cx, |i, cx| i.set_value("", cx));
    let anim_cfg = {
        let mut s = app.state.lock();
        s.settings_asr_tab = tab;
        s.models_table_page = 0;
        s.model_lang_filter = "all".into();
        s.open_dropdown = None;
        if let Some(id) = selected {
            s.settings_selected_asr_profile_id = id.to_owned();
        } else if let Some(first) = s
            .profiles
            .asr_profiles
            .iter()
            .find(|p| p.backend == tab)
            .map(|p| p.id.clone())
        {
            s.settings_selected_asr_profile_id = first;
        }
        s.config.animations.clone()
    };
    app.animator.trigger_tab_switch(&anim_cfg);
    app.load_selected_settings_profiles_into_inputs(cx);
    cx.notify();
}

#[derive(Clone, Copy)]
pub(in crate::pages) enum ModelAction {
    Download,
    DeleteWeights,
    RemoveCustom,
}

pub(in crate::pages) fn confirm_model_action(
    app: &SpeechTranslateApp,
    model_id: &str,
    action: ModelAction,
) {
    let mut s = app.state.lock();
    let Some(spec) = s.registry.spec(model_id) else {
        return;
    };
    let name = spec.display_name.clone();
    let id = spec.id.clone();
    let (title, body, button, danger) = match action {
        ModelAction::Download => {
            let size = if spec.size_mb > 0 {
                format!(" (about {} MB)", spec.size_mb)
            } else {
                String::new()
            };
            let prompt = format!("Download {name}{size} to your models folder?");
            if matches!(
                spec.kind,
                st_core::ModelKind::Asr | st_core::ModelKind::TranslationNmt
            ) {
                ("Download model?", prompt, "Download", false)
            } else {
                (
                    "Download optional speech helper?",
                    format!(
                        "{} {}\n\n{prompt}",
                        spec.description,
                        super::model_use::HELPER_HINT
                    ),
                    "Download files",
                    false,
                )
            }
        }
        ModelAction::DeleteWeights => (
            "Delete model files?",
            format!(
                "Delete the downloaded files for {name}? You can download them again from this list."
            ),
            "Delete",
            true,
        ),
        ModelAction::RemoveCustom => {
            let detail = if matches!(spec.source, ModelSource::LocalPath { .. }) {
                "Your original files will be kept."
            } else {
                "Any downloaded files for this model will also be deleted."
            };
            (
                "Delete custom model?",
                format!("Remove {name} from the catalog? {detail}"),
                "Delete",
                true,
            )
        }
    };
    let state = Arc::downgrade(&app.state);
    s.request_confirm(title, body, button, danger, move |s| {
        let Some(state) = state.upgrade() else { return };
        if s.download_cancels.contains_key(&id) {
            return;
        }
        let id = id.clone();
        let name = name.clone();
        if matches!(action, ModelAction::Download) {
            let Some(spec) = s.registry.spec(&id).cloned() else {
                return;
            };
            let dest_dir = s.registry.model_dir_for(&spec);
            let mirror = s.config.huggingface_mirror.clone();
            let cancel = CancellationToken::new();
            s.download_cancels.insert(id, cancel.clone());
            s.set_runtime_notice(InfoSeverity::Info, format!("Downloading {name}…"));
            s.tokio_rt
                .spawn(download_model(state, spec, dest_dir, mirror, cancel));
            return;
        }
        let registry = s.registry.clone();
        s.tokio_rt.spawn_blocking(move || {
            let result = registry.delete_downloaded_files(&id);
            let mut s = state.lock();
            s.nmt_files = None;
            let result = result.and_then(|_| {
                if matches!(action, ModelAction::RemoveCustom) {
                    s.registry.delete_custom_model(&id, false)?;
                    if s.editing_custom_model_id.as_deref() == Some(&id) {
                        s.editing_custom_model_id = None;
                        s.custom_model_modal_open = false;
                    }
                }
                Ok(())
            });
            match result {
                Ok(()) => s.set_notice(InfoSeverity::Info, format!("Deleted {name}.")),
                Err(err) => s.set_notice(
                    InfoSeverity::Error,
                    format!("Could not delete {name}. {err}"),
                ),
            }
        });
    });
}

pub(crate) async fn download_model(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    spec: st_core::ModelSpec,
    dest_dir: std::path::PathBuf,
    mirror: String,
    cancel: CancellationToken,
) {
    let downloader = ModelDownloader::new(mirror);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    // The result also covers failures before a progress event (network, disk,
    // checksum). Drain progress first, then publish exactly one final outcome.
    let progress = async {
        while let Some(event) = rx.recv().await {
            if let DownloadEvent::Progress(p) = event {
                state.lock().update_model_progress(p);
            }
        }
    };
    let (result, ()) = tokio::join!(
        downloader.download_model(&spec, &dest_dir, cancel, Some(tx)),
        progress,
    );
    let mut s = state.lock();
    s.active_downloads.remove(&spec.id);
    s.download_cancels.remove(&spec.id);
    if spec.kind == st_core::ModelKind::TranslationNmt {
        s.nmt_files = None;
    }
    let name = &spec.display_name;
    use st_models::downloader::DownloadError;
    match result {
        Ok(path) => s.set_runtime_notice(
            InfoSeverity::Success,
            format!("Downloaded {name} → {}", path.display()),
        ),
        Err(DownloadError::Cancelled) => s.set_runtime_notice(
            InfoSeverity::Warning,
            format!("Cancelled download of {name}."),
        ),
        Err(err) => {
            // A custom model URL can contain temporary access credentials.
            let reason = match err {
                DownloadError::HttpStatus { status, .. } => format!("HTTP {status}"),
                DownloadError::Reqwest(e) => e.without_url().to_string(),
                other => other.to_string(),
            };
            s.set_runtime_notice(
                InfoSeverity::Error,
                format!("Download failed for {name}: {reason}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn model_progress_and_cancellation_reach_setup_log_once() {
        let dir = std::env::temp_dir().join(format!("st-download-{}", uuid::Uuid::new_v4()));
        let state = crate::state::AppState::init_in_dir(
            tokio::runtime::Handle::current(),
            Some(dir.clone()),
        );
        let cancel = CancellationToken::new();
        let spec = {
            let mut s = state.lock();
            let spec = s.registry.spec("kokoro-82m-onnx").unwrap().clone();
            s.download_cancels.insert(spec.id.clone(), cancel.clone());
            for downloaded_bytes in [1, 2, 25, 26] {
                s.update_model_progress(st_models::DownloadProgress {
                    model_id: spec.id.clone(),
                    filename: "weights.onnx".into(),
                    downloaded_bytes,
                    total_bytes: Some(100),
                    file_index: 1,
                    total_files: 2,
                });
            }
            assert!(s.setup_in_progress());
            let lines: Vec<_> = s
                .runtime_logs
                .iter()
                .filter(|l| l.contains("weights.onnx"))
                .collect();
            assert_eq!(lines.len(), 2);
            assert!(lines[1].contains("25%"));
            spec
        };
        // Cancel before polling the downloader so no network request can start.
        cancel.cancel();
        download_model(
            state.clone(),
            spec,
            dir.join("fixture"),
            String::new(),
            cancel,
        )
        .await;
        {
            let s = state.lock();
            assert!(!s.setup_in_progress());
            assert_eq!(
                s.runtime_logs
                    .iter()
                    .filter(|l| l.contains("Cancelled download"))
                    .count(),
                1
            );
        }
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }
}

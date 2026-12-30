use crate::app_view::SpeechTranslateApp;
use crate::pages::settings::{ModelAction, confirm_model_action};
use crate::state::InfoSeverity;
use st_core::{ModelRuntime, TtsBackendTab};
use st_models::{DownloadProgress, ModelRegistry, dir_total_size_bytes};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

pub(super) fn tts_catalog_key(tab: TtsBackendTab) -> String {
    format!("tts:{}", tab.engine_id())
}

fn catalog_date(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|d| {
            format!(
                "Checked {}",
                d.with_timezone(&chrono::Local).format("%b %d · %H:%M")
            )
        })
        .unwrap_or_else(|| "Cached".into())
}

pub(crate) fn read_cached_tts_listings(app: &SpeechTranslateApp) {
    let state = app.state.clone();
    let (dir, rt) = {
        let s = state.lock();
        (s.paths.cache_dir.clone(), s.tokio_rt.clone())
    };
    rt.spawn(async move {
        for tab in [
            TtsBackendTab::Pocket,
            TtsBackendTab::Kokoro,
            TtsBackendTab::Piper,
        ] {
            let path = st_models::listing::tts_file(&dir, tab);
            if let Ok(bytes) = tokio::fs::read(path).await
                && let Ok(listing) =
                    serde_json::from_slice::<st_models::listing::TtsListing>(&bytes)
            {
                let key = tts_catalog_key(tab);
                let mut s = state.lock();
                if s.paths.cache_dir != dir {
                    return;
                }
                if !s.catalog_status.contains_key(&key) && !s.catalog_loading.contains(&key) {
                    listing.apply(&mut s.registry, tab);
                    s.catalog_status
                        .insert(key, catalog_date(listing.timestamp));
                    s.notify_ui();
                }
            }
        }
    });
}

pub(crate) fn refresh_tts_listing(app: &SpeechTranslateApp, tab: TtsBackendTab, force: bool) {
    if !app.catalog_online
        || !matches!(
            tab,
            TtsBackendTab::Pocket | TtsBackendTab::Kokoro | TtsBackendTab::Piper
        )
    {
        return;
    }
    let state = app.state.clone();
    let key = tts_catalog_key(tab);
    let (dir, rt, reg, proxy) = {
        let mut s = state.lock();
        if !s.catalog_loading.insert(key.clone()) {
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
        use st_models::listing::{TtsListing, refresh_tts, tts_file};
        let path = tts_file(&dir, tab);
        let old = tokio::fs::read(&path)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<TtsListing>(&bytes).ok());
        let fresh = old.as_ref().is_some_and(|cache| {
            (0..86400).contains(&(chrono::Utc::now().timestamp() - cache.timestamp))
        });
        let mut warning = None;
        let current = if fresh && !force {
            old
        } else {
            match refresh_tts(&reg, tab, proxy).await {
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
        s.catalog_loading.remove(&key);
        if s.paths.cache_dir != dir {
            return;
        }
        if let Some(listing) = current {
            listing.apply(&mut s.registry, tab);
            s.catalog_status
                .insert(key.clone(), catalog_date(listing.timestamp));
        }
        if let Some(msg) = warning {
            s.catalog_status.insert(key, msg);
        }
        s.notify_ui();
    });
}

pub(super) fn confirm_tts_model_action(
    app: &SpeechTranslateApp,
    model_id: &str,
    action: ModelAction,
) {
    let pocket_lang = {
        let s = app.state.lock();
        s.registry.spec(model_id).and_then(|spec| {
            if matches!(action, ModelAction::Download) && spec.runtime == ModelRuntime::PocketTts {
                ModelRegistry::pocket_lang_key(spec).map(|lang| {
                    (
                        spec.clone(),
                        lang.to_string(),
                        s.runtime_packs
                            .iter()
                            .find(|p| p.id == "pocket-tts" && p.ready)
                            .and_then(|p| p.primary_file.as_deref())
                            .map(PathBuf::from),
                    )
                })
            } else {
                None
            }
        })
    };

    let Some((spec, lang, exe_opt)) = pocket_lang else {
        confirm_model_action(app, model_id, action);
        return;
    };

    let Some(exe) = exe_opt else {
        app.state.lock().set_notice(
            InfoSeverity::Warning,
            "Install the Pocket TTS runtime above first so weights download into its cache.",
        );
        return;
    };

    let name = spec.display_name.clone();
    let size = if spec.size_mb > 0 {
        format!(" (about {} MB)", spec.size_mb)
    } else {
        String::new()
    };
    let state = Arc::downgrade(&app.state);
    app.state.lock().request_confirm(
        "Download model?",
        format!("Download {name}{size} into your Pocket TTS cache?"),
        "Download",
        false,
        move |s| {
            let Some(state) = state.upgrade() else {
                return;
            };
            if s.download_cancels.contains_key(&spec.id) {
                return;
            }
            let home = s.paths.models_dir.join("tts").join("pocket-tts");
            let proxy = s
                .config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads);
            let cancel = CancellationToken::new();
            s.download_cancels.insert(spec.id.clone(), cancel.clone());
            s.set_runtime_notice(InfoSeverity::Info, format!("Downloading {name}…"));
            s.update_model_progress(DownloadProgress {
                model_id: spec.id.clone(),
                filename: format!("languages/{lang}/model.safetensors"),
                downloaded_bytes: 0,
                total_bytes: (spec.size_mb > 0).then(|| spec.size_mb as u64 * 1_000_000),
                file_index: 1,
                total_files: 1,
            });
            s.tokio_rt.spawn(predownload_pocket_model(
                state,
                spec.clone(),
                lang.clone(),
                exe.clone(),
                home,
                proxy,
                cancel,
            ));
        },
    );
}

async fn predownload_pocket_model(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    spec: st_core::ModelSpec,
    lang: String,
    exe: PathBuf,
    home: PathBuf,
    proxy: Option<String>,
    cancel: CancellationToken,
) {
    let model_id = spec.id.clone();
    let expected_bytes = (spec.size_mb > 0).then(|| spec.size_mb as u64 * 1_000_000);
    let filename = format!("languages/{lang}/model.safetensors");
    if let Err(err) = tokio::fs::create_dir_all(&home).await {
        let mut s = state.lock();
        s.active_downloads.remove(&model_id);
        s.download_cancels.remove(&model_id);
        s.set_runtime_notice(
            InfoSeverity::Error,
            format!("Cannot create Pocket TTS folder: {err}"),
        );
        return;
    }

    let baseline_bytes = dir_total_size_bytes(&home);
    let voice = st_tts::pocket::default_voice(&lang);
    let mut cmd = Command::new(&exe);
    cmd.env("HF_HOME", &home)
        .args([
            "generate",
            "--quiet",
            "--language",
            &lang,
            "--voice",
            voice,
            "--text",
            ".",
            "--output-path",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(p) = &proxy {
        cmd.env("HTTPS_PROXY", p);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let mut s = state.lock();
            s.active_downloads.remove(&model_id);
            s.download_cancels.remove(&model_id);
            s.set_runtime_notice(
                InfoSeverity::Error,
                format!("Cannot run Pocket TTS to download weights: {err}"),
            );
            return;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b".").await;
    }

    let stderr_task = child.stderr.take().map(|mut err_pipe| {
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut buf = Vec::new();
            let _ = err_pipe.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).into_owned()
        })
    });
    let mut poll = tokio::time::interval(Duration::from_millis(250));
    let mut cancelled = false;
    let status = loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                cancelled = true;
                break None;
            }
            res = child.wait() => {
                break Some(res);
            }
            _ = poll.tick() => {
                let current = dir_total_size_bytes(&home);
                let delta = current.saturating_sub(baseline_bytes);
                let mut s = state.lock();
                if let Some(mut prog) = s.active_downloads.get(&model_id).cloned() {
                    prog.downloaded_bytes = match expected_bytes {
                        Some(tot) => delta.min(tot.saturating_sub(1)),
                        None => delta,
                    };
                    s.update_model_progress(prog);
                }
            }
        }
    };

    let stderr_text = match stderr_task {
        Some(handle) => handle.await.unwrap_or_default(),
        None => String::new(),
    };

    let mut s = state.lock();
    s.active_downloads.remove(&model_id);
    s.download_cancels.remove(&model_id);
    if cancelled {
        s.set_runtime_notice(InfoSeverity::Warning, format!("Cancelled '{model_id}'"));
        return;
    }
    match status {
        Some(Ok(st)) if st.success() => {
            s.set_runtime_notice(
                InfoSeverity::Success,
                format!("Downloaded '{}' → {}", spec.display_name, home.display()),
            );
        }
        Some(Ok(st)) => {
            s.set_runtime_notice(
                InfoSeverity::Error,
                format!(
                    "Download failed for {}: {}",
                    spec.display_name,
                    st_tts::pocket::format_pocket_failure(st, &stderr_text)
                ),
            );
        }
        Some(Err(err)) => {
            s.set_runtime_notice(
                InfoSeverity::Error,
                format!("Download failed for {}: {err}", spec.display_name),
            );
        }
        None => {
            let _ = filename;
        }
    }
}

/// Read companion files once per selected local model, outside the GPUI render pass.
pub(super) fn request_voice_info(app: &SpeechTranslateApp, id: &str, ready: bool) {
    let state = app.state.clone();
    let (path, runtime, rt) = {
        let mut s = state.lock();
        let selected = s
            .registry
            .spec(id)
            .filter(|spec| {
                ready
                    && matches!(
                        spec.runtime,
                        ModelRuntime::OnnxKokoroTts | ModelRuntime::OnnxPiperTts
                    )
            })
            .and_then(|spec| Some((s.registry.primary_file_for(spec)?, spec.runtime.clone())));
        let Some((path, runtime)) = selected else {
            s.local_voice_info = Default::default();
            return;
        };
        if s.local_voice_info.path.as_ref() == Some(&path) {
            return;
        }
        s.local_voice_info = crate::state::LocalVoiceInfo {
            path: Some(path.clone()),
            ..Default::default()
        };
        (path, runtime, s.tokio_rt.clone())
    };
    rt.spawn_blocking(move || {
        let mut info = crate::state::LocalVoiceInfo::default();
        if runtime == ModelRuntime::OnnxPiperTts {
            info.piper = st_tts::piper::PiperVoiceMeta::load_for_onnx(&path);
        } else if let Some(parent) = path.parent()
            && let Ok(files) = std::fs::read_dir(parent.join("voices"))
        {
            for entry in files.flatten() {
                let p = entry.path();
                if p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
                    && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                {
                    info.speakers.push(stem.to_owned());
                }
            }
        }
        let mut s = state.lock();
        if s.local_voice_info.path.as_ref() == Some(&path) {
            info.path = Some(path);
            s.local_voice_info = info;
            s.notify_ui();
        }
    });
}

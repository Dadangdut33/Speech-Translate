use super::{AppState, BannerNotice, InfoSeverity, LogEntry, PendingConfirm};
use chrono::Local;
use parking_lot::Mutex;
use st_audio::{list_audio_devices, play_sound_cue};
use st_core::{AppDatabase, AppPaths};
use st_models::{ModelRegistry, inspect_runtime_packs_full};
use std::path::PathBuf;
use std::sync::Arc;

impl AppState {
    pub fn play_sound(&self, action_id: &str) {
        if !self.config.sound.enabled {
            return;
        }
        if let Some(act) = self.config.sound.actions.iter().find(|a| a.id == action_id) {
            if act.enabled {
                play_sound_cue(&act.sound_id, &act.custom_path, self.config.sound.volume);
            }
        }
    }

    pub fn any_toolbar_open(&self) -> bool {
        self.combined_toolbar_win.is_some()
            || self.source_toolbar_win.is_some()
            || self.translated_toolbar_win.is_some()
    }

    /// Only pass operational metadata here. Notices can contain private user content.
    pub(crate) fn log_event(&mut self, level: &str, component: &str, message: &str) {
        match level {
            "WARN" => tracing::warn!(component, "{message}"),
            "ERROR" => tracing::error!(component, "{message}"),
            _ => tracing::info!(component, "{message}"),
        }
        self.push_log(level, component, message);
    }

    pub fn push_log(&mut self, level: &str, target: &str, msg: impl Into<String>) {
        let message = msg.into();
        self.app_log_revision = self.app_log_revision.wrapping_add(1);
        if self.logs.len() >= 400 {
            self.logs.pop_front();
        }
        self.logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: level.to_string(),
            target: target.to_string(),
            message,
        });
    }

    pub fn invalidate_voice_preview(&mut self) {
        self.voice_preview.generation = self.voice_preview.generation.wrapping_add(1);
        self.voice_preview_running = false;
        self.voice_preview.player.clear();
        self.voice_preview.duration_ms = 0;
        self.voice_preview.signature.clear();
    }

    pub fn set_notice(&mut self, severity: InfoSeverity, message: impl Into<String>) {
        let msg = message.into();
        let lvl = match severity {
            InfoSeverity::Info | InfoSeverity::Success => "INFO",
            InfoSeverity::Warning => "WARN",
            InfoSeverity::Error => "ERROR",
        };
        match severity {
            InfoSeverity::Error => {
                tracing::error!(target: "st_ui", "{msg}");
                self.play_sound("error_alert");
            }
            InfoSeverity::Warning => {
                tracing::warn!(target: "st_ui", "{msg}");
            }
            InfoSeverity::Info | InfoSeverity::Success => {}
        }
        self.push_log(lvl, "st_ui", msg.clone());
        self.notice = Some(BannerNotice {
            severity,
            message: msg,
            created_at: std::time::Instant::now(),
        });
        self.notify_ui();
    }

    pub fn request_confirm(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        confirm_label: impl Into<String>,
        danger: bool,
        on_confirm: impl Fn(&mut AppState) + Send + Sync + 'static,
    ) {
        self.pending_confirm = Some(PendingConfirm {
            title: title.into(),
            body: body.into(),
            confirm_label: confirm_label.into(),
            danger,
            on_confirm: Arc::new(on_confirm),
        });
        self.notify_ui();
    }

    pub fn save_all(&self) {
        if self.is_recording {
            let _ = self.capture_settings.send(());
        }
        let _ = self.config.save(&self.paths.config_file());
        let _ = self.profiles.save(&self.paths.profiles_file());
        let _ = self.registry.save();
        if let Some(db) = &self.db {
            let _ = db.save_config(&self.config);
            let _ = db.save_hallucination_packs(&self.hallucination_packs);
            let _ = db.save_overlay_toolbar(&self.overlay_toolbar);
            let _ = db.save_custom_tasks(&self.custom_tasks);
        }
    }

    /// Marks configuration dirty during smooth slider dragging so disk/SQLite writes
    /// are coalesced once drag ends or after a short debounce instead of every frame.
    pub fn mark_save_dirty(&mut self) {
        self.dirty_save_at = Some(std::time::Instant::now());
    }

    pub fn flush_dirty_save(&mut self) -> bool {
        if self.dirty_save_at.take().is_some() {
            self.save_all();
            true
        } else {
            false
        }
    }

    pub fn flush_dirty_save_if_due(&mut self, min_idle_ms: u64) -> bool {
        if let Some(ts) = self.dirty_save_at {
            if ts.elapsed().as_millis() as u64 >= min_idle_ms {
                self.dirty_save_at = None;
                self.save_all();
                return true;
            }
        }
        false
    }

    pub fn relocate_base_dir(&mut self, new_base: PathBuf) -> Result<(), String> {
        let new_paths = AppPaths::set_base_dir(&new_base).map_err(|e| e.to_string())?;
        self.paths = new_paths.clone();
        self.db = AppDatabase::open(&new_paths.db_file()).ok();
        self.registry =
            ModelRegistry::load(new_paths.user_models_file(), new_paths.models_dir.clone());
        self.refresh_runtime_packs();
        self.save_all();
        self.set_notice(
            InfoSeverity::Success,
            format!(
                "Base data directory switched to {}",
                new_paths.base_dir.display()
            ),
        );
        Ok(())
    }

    /// Update or reset (`None` -> `"auto"`) an individual managed feature directory under Storage settings.
    pub fn set_dir_override(&mut self, slot: &str, dir: Option<PathBuf>) {
        let val = dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "auto".into());
        match slot {
            "models" => self.config.models_dir = val,
            "exports" => self.config.exports_dir = val,
            "runtimes" => self.config.runtimes_dir = val,
            "hallucinations" => self.config.hallucinations_dir = val,
            "cache" => self.config.cache_dir = val,
            "logs" => self.config.logs_dir = val,
            _ => return,
        }
        self.paths = AppPaths::resolve_from_base_with_overrides(
            self.paths.base_dir.clone(),
            Some(&self.config.models_dir),
            Some(&self.config.exports_dir),
            Some(&self.config.runtimes_dir),
            Some(&self.config.hallucinations_dir),
            Some(&self.config.cache_dir),
            Some(&self.config.logs_dir),
        );
        let _ = self.paths.ensure_dirs();
        if slot == "models" {
            self.registry.set_models_dir(self.paths.models_dir.clone());
        }
        if slot == "runtimes" {
            self.refresh_runtime_packs();
        }
        self.save_all();
    }

    pub(super) fn find_rust_runtimes(
        dir: &std::path::Path,
        mode: st_core::RuntimeResolutionMode,
    ) -> std::collections::HashMap<st_core::RustEngine, PathBuf> {
        st_core::RustEngine::ALL
            .into_iter()
            .filter_map(|e| st_models::rust_asr::locate(e, dir, mode).map(|p| (e, p)))
            .collect()
    }

    pub fn refresh_runtime_packs(&mut self) {
        self.kyutai = st_models::kyutai::Availability::inspect(&self.paths.runtimes_dir);
        self.rust_runtimes = Self::find_rust_runtimes(
            &self.paths.runtimes_dir,
            self.config.runtime_resolution_mode,
        );
        self.runtime_packs = inspect_runtime_packs_full(
            &self.paths.runtimes_dir,
            self.config.runtime_resolution_mode,
            st_asr::WHISPER_CPP_ENABLED,
            st_asr::ONNX_ENABLED,
        );
    }

    pub fn set_runtime_resolution_mode(&mut self, mode: st_core::RuntimeResolutionMode) {
        self.config.runtime_resolution_mode = mode;
        self.refresh_runtime_packs();
        self.save_all();
    }

    pub(crate) fn setup_in_progress(&self) -> bool {
        !self.runtime_installs.is_empty()
            || !self.runtime_cancels.is_empty()
            || !self.download_cancels.is_empty()
            || !self.active_downloads.is_empty()
    }

    /// Report file changes and coarse milestones without filling the log on every network chunk.
    pub(crate) fn update_model_progress(&mut self, progress: st_models::DownloadProgress) {
        let name = &progress.model_id;
        let milestone = |p: &st_models::DownloadProgress| match p.total_bytes {
            Some(total) if total > 0 => (p.fraction() * 4.0) as u64,
            _ => p.downloaded_bytes / (32 * 1024 * 1024),
        };
        if self.active_downloads.get(name).is_none_or(|prev| {
            prev.file_index != progress.file_index
                || prev.filename != progress.filename
                || milestone(prev) != milestone(&progress)
        }) {
            let size = if progress.total_bytes.is_some_and(|total| total > 0) {
                format!("{:.0}%", progress.fraction() * 100.)
            } else {
                format!("{:.1} MiB", progress.downloaded_bytes as f64 / 1048576.)
            };
            self.push_runtime_log(format!(
                "{name} [{}/{}] {}  {size}",
                progress.file_index, progress.total_files, progress.filename
            ));
        }
        self.active_downloads
            .insert(progress.model_id.clone(), progress);
        self.notify_ui();
    }

    /// Keep setup outcomes available after the transient banner disappears.
    pub(crate) fn set_runtime_notice(
        &mut self,
        severity: InfoSeverity,
        message: impl Into<String>,
    ) {
        let message = message.into();
        match severity {
            InfoSeverity::Error => self.push_runtime_log(format!("ERROR: {message}")),
            InfoSeverity::Warning => self.push_runtime_log(format!("WARN: {message}")),
            _ => self.push_runtime_log(message.clone()),
        }
        self.set_notice(severity, message);
    }

    pub fn push_runtime_log(&mut self, msg: impl Into<String>) {
        self.setup_log_revision = self.setup_log_revision.wrapping_add(1);
        if self.runtime_logs.len() >= 120 {
            self.runtime_logs.pop_front();
        }
        let ts = Local::now().format("%H:%M:%S");
        self.runtime_logs
            .push_back(format!("[{ts}] {}", msg.into()));
    }

    pub fn refresh_hardware(state: &Arc<Mutex<Self>>) {
        let state = state.clone();
        let (rt, dir, mode) = {
            let s = state.lock();
            (
                s.tokio_rt.clone(),
                s.paths.runtimes_dir.clone(),
                s.config.runtime_resolution_mode,
            )
        };
        rt.spawn_blocking(move || {
            let devices = list_audio_devices();
            let packs = inspect_runtime_packs_full(
                &dir,
                mode,
                st_asr::WHISPER_CPP_ENABLED,
                st_asr::ONNX_ENABLED,
            );
            let mut s = state.lock();
            if s.quitting {
                return;
            }
            if s.paths.runtimes_dir == dir && s.config.runtime_resolution_mode == mode {
                s.runtime_packs = packs;
            }
            s.audio_devices = devices;
            s.telemetry_snapshot = s.telemetry.snapshot();
            let policy = s.config.performance.clone();
            s.perf_snapshot = s.worker_manager.sample_now(&policy);
            s.notify_ui();
        });
    }
}

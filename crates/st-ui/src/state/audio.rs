use super::AppState;
use tokio_util::sync::CancellationToken;

impl AppState {
    /// Returns `(current_label, options)` for either Microphone or System Loopback audio device selectors.
    pub fn audio_device_dropdown(
        &self,
        mode: st_core::AudioCaptureMode,
    ) -> (String, Vec<crate::dropdown_window::DropdownOption>) {
        use crate::dropdown_window::DropdownOption;
        use st_audio::AudioDeviceKind;

        let (kind, selected, default_label, icon) = match mode {
            st_core::AudioCaptureMode::Both => {
                let (_, mut mic) =
                    self.audio_device_dropdown(st_core::AudioCaptureMode::Microphone);
                let (_, mut speaker) =
                    self.audio_device_dropdown(st_core::AudioCaptureMode::SystemLoopback);
                for option in &mut mic {
                    option.id.insert_str(0, "mic:");
                }
                for option in &mut speaker {
                    option.id.insert_str(0, "speaker:");
                }
                mic.extend(speaker);
                return ("Mic + Speaker".into(), mic);
            }
            st_core::AudioCaptureMode::Microphone => (
                AudioDeviceKind::Microphone,
                self.config.audio.preferred_mic_device.as_deref(),
                "Default Microphone",
                "mic",
            ),
            st_core::AudioCaptureMode::SystemLoopback => (
                AudioDeviceKind::SystemLoopback,
                self.config.audio.preferred_loopback_device.as_deref(),
                "Default System Audio",
                "speaker",
            ),
        };
        let mut opts = vec![DropdownOption::with_icon(
            "__default__",
            default_label,
            icon,
            selected.is_none(),
        )];
        for d in self.audio_devices.iter().filter(|d| d.kind == kind) {
            let is_sel = selected == Some(d.name.as_str()) || selected == Some(d.id.as_str());
            let lbl = if d.is_default {
                format!("{} (System Default)", d.name)
            } else {
                d.name.clone()
            };
            opts.push(DropdownOption::with_icon(d.name.clone(), lbl, icon, is_sel));
        }
        let current_label = selected
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| default_label.to_string());
        (current_label, opts)
    }

    pub fn set_preferred_audio_device(&mut self, mode: st_core::AudioCaptureMode, value: &str) {
        let val = if value == "__default__" || value.trim().is_empty() {
            None
        } else {
            Some(value.to_string())
        };
        match mode {
            st_core::AudioCaptureMode::Both => {
                if let Some(name) = value.strip_prefix("mic:") {
                    self.set_preferred_audio_device(st_core::AudioCaptureMode::Microphone, name);
                } else if let Some(name) = value.strip_prefix("speaker:") {
                    self.set_preferred_audio_device(
                        st_core::AudioCaptureMode::SystemLoopback,
                        name,
                    );
                }
                return;
            }
            st_core::AudioCaptureMode::Microphone => {
                self.config.audio.preferred_mic_device = val;
            }
            st_core::AudioCaptureMode::SystemLoopback => {
                self.config.audio.preferred_loopback_device = val;
            }
        }
        self.save_all();
    }

    pub(crate) fn set_stream_interval(&mut self, value: u32) {
        let ms = st_core::config::stream_interval_ms(value);
        if ms == self.config.streaming_interval_ms {
            return;
        }
        self.config.streaming_interval_ms = ms;
        if let Some(h) = &self.capture_handle {
            h.update_streaming(self.config.true_live_streaming, ms);
        }
        self.mark_save_dirty();
        self.notify_ui();
    }

    pub fn live_vad_config(&self) -> st_core::VadConfig {
        let prep = self
            .profiles
            .active_asr()
            .map(|a| &a.preprocessing)
            .cloned()
            .unwrap_or_default();
        let mut vad_cfg = prep.to_live_vad_config(self.effective_vad());
        vad_cfg.max_segment_secs = vad_cfg.max_segment_secs.clamp(2, 6);
        vad_cfg.min_silence_ms = vad_cfg.min_silence_ms.clamp(180, 1500);
        vad_cfg
    }

    /// Pushes updated per-profile preprocessing/VAD parameters straight into any live
    /// capture or monitor stream so threshold & noise removal changes apply instantly.
    pub fn sync_live_audio_preprocessing(&self) {
        let Some(asr) = self.profiles.active_asr() else {
            return;
        };
        let vad_cfg = self.live_vad_config();
        if let Some(h) = &self.capture_handle {
            h.update_preprocessing(asr.preprocessing.clone(), vad_cfg.clone());
            h.update_streaming(
                self.config.true_live_streaming,
                self.config.streaming_interval_ms,
            );
        }
        if let Some(h) = &self.monitor_handle {
            h.update_preprocessing(asr.preprocessing.clone(), vad_cfg);
        }
    }

    /// CPAL may pump Windows messages during endpoint discovery, start and teardown.
    /// Sequence transitions on the blocking pool, never inside a GPUI event or render.
    pub(crate) fn change_audio_device(
        &mut self,
        open: impl FnOnce(CancellationToken) + Send + 'static,
    ) {
        self.device_cancel.cancel();
        self.device_cancel = CancellationToken::new();
        let cancel = self.device_cancel.clone();
        let previous = self.device_task.take();
        let old_capture = self.capture_handle.take();
        let old_meter = self.monitor_handle.take();
        self.is_monitoring = false;
        self.device_task = Some(self.tokio_rt.spawn(async move {
            if let Some(previous) = previous {
                let _ = previous.await;
            }
            let result = tokio::task::spawn_blocking(move || {
                drop((old_capture, old_meter));
                if !cancel.is_cancelled() {
                    open(cancel);
                }
            })
            .await;
            if let Err(error) = result {
                tracing::error!(%error, "Audio device change failed");
            }
        }));
    }
}

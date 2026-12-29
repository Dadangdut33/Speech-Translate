//! Optional preloading before opening audio devices. Never invoke a web translator.
use super::*;

pub(super) struct Plan {
    kind: TranslatorKind,
    config: TranslatorConfig,
    from: String,
    to: String,
}

impl Plan {
    pub(super) fn new(s: &AppState) -> Option<Self> {
        if !s.config.enable_translate || !s.config.warm_local_translation {
            return None;
        }
        let id = &s.profiles.active_translator_profile_id;
        let (kind, mut profile) = s.resolve_translator_by_id(id);
        if !matches!(kind, TranslatorKind::LocalOnnxNmt | TranslatorKind::Argos) {
            return None;
        }
        profile.kind = kind.clone();
        let engine = s.profiles.active_asr()?.backend.short_tag();
        let resolve =
            |lang| resolve_language_key(&s.config.language_key_overrides, engine, id, lang);
        Some(Self {
            kind,
            config: build_translator_config_from_profile(
                &s.config.translation_settings(&s.paths),
                &profile,
            ),
            from: resolve(&s.config.source_language),
            to: resolve(&s.config.target_language),
        })
    }

    pub(super) async fn run(self, state: &Arc<Mutex<AppState>>, cancel: &CancellationToken) {
        {
            let mut s = state.lock();
            if cancel.is_cancelled() || s.quitting || !s.config.enable_translate {
                return;
            }
            s.live_stage = Some("Warming up local translation…".into());
            s.notify_ui();
        }
        let warm =
            st_translate::warm_local_translation(&self.kind, &self.config, &self.from, &self.to);
        let error = tokio::select! {
            biased;
            _ = cancel.cancelled() => return,
            result = tokio::time::timeout(Duration::from_secs(60), warm) => match result {
                Ok(Ok(())) => return,
                Ok(Err(message)) => message,
                Err(_) => "Timed out after 60 seconds".to_owned(),
            }
        };
        let mut s = state.lock();
        if !cancel.is_cancelled() && !s.quitting {
            s.set_notice(
                InfoSeverity::Warning,
                format!("Local translation warm-up failed. {error} Recording will continue."),
            );
            s.notify_ui();
        }
    }
}

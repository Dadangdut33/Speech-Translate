//! Provisional speech is display-only. Each input has at most one request in
//! flight and a single replaceable pending value. Finals use a separate queue.
use super::AppState;
use parking_lot::Mutex;
use st_core::{AudioCaptureMode, TranslatorKind, resolve_language_key};
use std::sync::Weak;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

type Input = Option<AudioCaptureMode>;

#[derive(Default)]
pub(super) struct Lane {
    source: Option<String>,
    translated: Option<String>,
    worker: Option<Worker>,
}

struct Worker {
    route: Route,
    latest: watch::Sender<String>,
    cancel: CancellationToken,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Clone, PartialEq)]
struct Route {
    profile: String,
    source: String,
    target: String,
}

impl Route {
    fn current(s: &AppState) -> Option<Self> {
        if !s.config.translate_predictions
            || !s.config.enable_translate
            || !s.config.true_live_streaming
            || !s.is_recording
            || s.is_paused
        {
            return None;
        }
        let engine = s.profiles.active_asr()?.backend.short_tag();
        let profile = &s.profiles.active_translator_profile_id;
        let resolve =
            |lang| resolve_language_key(&s.config.language_key_overrides, engine, profile, lang);
        Some(Self {
            profile: profile.clone(),
            source: resolve(&s.config.source_language),
            target: resolve(&s.config.target_language),
        })
    }
}

fn index(input: Input) -> usize {
    usize::from(input == Some(AudioCaptureMode::SystemLoopback))
}

impl AppState {
    fn refresh_partials(&mut self, split: bool) {
        let lines = |field: fn(&Lane) -> &Option<String>| {
            if !split {
                return field(&self.predictions[0]).clone();
            }
            let lines = ["Mic", "Speaker"]
                .into_iter()
                .zip(&self.predictions)
                .filter_map(|(name, lane)| {
                    field(lane).as_ref().map(|line| format!("{name} · {line}"))
                })
                .collect::<Vec<_>>()
                .join("\n");
            (!lines.is_empty()).then_some(lines)
        };
        self.live_partial_text = lines(|lane| &lane.source);
        self.live_partial_translated = lines(|lane| &lane.translated);
    }

    pub(crate) fn partial(&mut self, input: Input, text: Option<String>, native: bool) {
        if input.is_none() {
            self.predictions = Default::default();
        }
        self.predictions[index(input)] = Lane {
            translated: if native { text.clone() } else { None },
            source: text,
            worker: None,
        };
        self.refresh_partials(input.is_some());
    }

    pub(crate) fn stop_prediction_translations(&mut self) {
        for lane in &mut self.predictions {
            lane.worker = None;
            lane.translated = None;
        }
        self.live_partial_translated = None;
        self.pending_previews = Default::default();
    }

    pub(crate) fn toggle_translation(&mut self) {
        self.config.enable_translate = !self.config.enable_translate;
        if !self.config.enable_translate {
            self.stop_prediction_translations();
        }
    }

    pub(crate) fn finish_prediction(&mut self, input: Input) {
        let lane = &mut self.predictions[index(input)];
        // Cancel the request immediately. Keep the last successful preview visible
        // during final recognition until the source segment is published.
        lane.worker = None;
    }

    pub(crate) fn hold_prediction(&mut self, input: Input, id: uuid::Uuid) {
        let i = index(input);
        self.pending_previews[i] = self.predictions[i].translated.take().map(|text| (id, text));
    }

    pub(crate) fn predict_translation(
        &mut self,
        state: Weak<Mutex<AppState>>,
        input: Input,
        text: String,
        capture: &CancellationToken,
    ) {
        let Some(route) = Route::current(self) else {
            self.partial(input, Some(text), false);
            return;
        };
        let lane = &mut self.predictions[index(input)];
        if let Some(worker) = &lane.worker
            && worker.route == route
            && !worker.latest.is_closed()
            && !worker.cancel.is_cancelled()
        {
            if lane.source.as_ref() == Some(&text) {
                return;
            }
            // Corrections belong to the same utterance. Keep its last successful
            // translation until the corrected preview succeeds.
            lane.source = Some(text.clone());
            worker.latest.send_replace(text);
            self.refresh_partials(input.is_some());
            return;
        }

        let (kind, mut profile) = self.resolve_translator_by_id(&route.profile);
        if kind == TranslatorKind::WhisperNativeToEnglish {
            self.partial(input, Some(text), false);
            return;
        }
        profile.kind = kind;
        let config = crate::app_view::build_translator_config_from_profile(
            &self.config.translation_settings(&self.paths),
            &profile,
        );
        let cancel = capture.child_token();
        let (latest, mut receiver) = watch::channel(text.clone());
        self.predictions[index(input)] = Lane {
            source: Some(text),
            translated: None,
            worker: Some(Worker {
                route: route.clone(),
                latest,
                cancel: cancel.clone(),
            }),
        };
        self.refresh_partials(input.is_some());
        self.tokio_rt.spawn(async move {
            let translate = async {
                loop {
                    // Coalesce quick corrections and allow an imminent final to cancel before sending.
                    tokio::time::sleep(std::time::Duration::from_millis(75)).await;
                    let text = receiver.borrow_and_update().clone();
                    let prompt = (!profile.system_template.is_empty())
                        .then_some(profile.system_template.as_str());
                    let result = st_translate::translate_texts(
                        &profile.kind,
                        &config,
                        std::slice::from_ref(&text),
                        &route.source,
                        &route.target,
                        prompt,
                    )
                    .await;
                    {
                        let Some(state) = state.upgrade() else {
                            return;
                        };
                        let mut s = state.lock();
                        if cancel.is_cancelled() || Route::current(&s).as_ref() != Some(&route) {
                            return;
                        }
                        let lane = &mut s.predictions[index(input)];
                        if lane
                            .source
                            .as_ref()
                            .is_some_and(|current| current.starts_with(&text))
                            && let Ok(values) = result
                            && let Some(value) =
                                values.into_iter().next().filter(|v| !v.trim().is_empty())
                        {
                            lane.translated = Some(value);
                            s.refresh_partials(input.is_some());
                            s.notify_ui();
                        }
                    }
                    if receiver.changed().await.is_err() {
                        return;
                    }
                }
            };
            tokio::select! {
                biased;
                _=cancel.cancelled()=>{},
                _=translate=>{},
            }
        });
    }
}

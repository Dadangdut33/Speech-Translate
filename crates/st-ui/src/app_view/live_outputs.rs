//! Each capture owns two ordered workers. Network and playback latency must never
//! hold up recognition, and a stopped capture must not publish late results.
use super::*;
use st_core::{S2sConfig, S2sSpeakSource, Segment};
use std::{future::Future, pin::Pin};

type Job = Pin<Box<dyn Future<Output = ()> + Send>>;

#[derive(Clone)]
pub(super) struct OutputQueue {
    sender: tokio::sync::mpsc::Sender<Job>,
    name: &'static str,
}

impl OutputQueue {
    fn new(name: &'static str, capacity: usize, cancel: CancellationToken) -> Self {
        let (sender, mut jobs) = tokio::sync::mpsc::channel::<Job>(capacity);
        tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => {},
                _ = async { while let Some(job) = jobs.recv().await {job.await;} } => {},
            }
        });
        Self { sender, name }
    }

    #[cfg(test)]
    pub(super) async fn closed_for_test(&self) {
        self.sender.closed().await;
    }

    pub(super) fn submit(
        &self,
        state: &Arc<Mutex<AppState>>,
        job: impl Future<Output = ()> + Send + 'static,
    ) {
        if let Err(tokio::sync::mpsc::error::TrySendError::Full(_)) =
            self.sender.try_send(Box::pin(job))
        {
            state.lock().set_notice(
                InfoSeverity::Warning,
                format!(
                    "{} is falling behind. Skipped this output and kept the original transcript.",
                    self.name
                ),
            );
        }
    }

    pub(super) fn enqueue_speech(
        &self,
        state: &Arc<Mutex<AppState>>,
        job: Speech,
        segments: &[Segment],
        target: &str,
    ) {
        let translated = job.cfg.speak_source == S2sSpeakSource::Translated;
        let mut has_translation = false;
        let mut text = Vec::new();
        for seg in segments {
            if translated
                && let Some(tl) = seg
                    .translated_text
                    .as_ref()
                    .filter(|s| !s.trim().is_empty())
            {
                has_translation = true;
                text.push(tl.as_str());
            } else {
                text.push(seg.text.as_str());
            }
        }
        let text = text.join(" ");
        if text.trim().is_empty() {
            return;
        }
        let st = state.clone();
        let language = if has_translation {
            target.to_string()
        } else {
            job.source_voice
        };
        let last_id = segments.last().map(|seg| seg.id);
        self.submit(state, async move {
            let Some(output) = job.output else {
                let mut s = st.lock();
                s.last_s2s_status =
                    "No TTS voice model ready. Configure a voice in Settings → TTS / S2S.".into();
                s.notify_ui();
                return;
            };
            let output = output.with_language(&language);
            let dest = job
                .cfg
                .output_device
                .clone()
                .unwrap_or_else(|| "System Default Output".into());
            {
                let mut s = st.lock();
                if !s.config.s2s.enabled
                    || !s
                        .live_transcript
                        .segments
                        .iter()
                        .rev()
                        .any(|seg| Some(seg.id) == last_id)
                {
                    return;
                }
                s.last_s2s_status = format!("Speaking via {} → {dest}", output.voice());
                s.last_s2s_spoken = Some(text.clone());
                s.notify_ui();
            }
            let result = output
                .speak(&text, job.cfg.speed, job.cfg.output_device)
                .await;
            let mut s = st.lock();
            s.last_s2s_status = match result {
                Ok(()) => format!("Spoke to {dest}"),
                Err(e) => format!("TTS error: {e}"),
            };
            s.notify_ui();
        });
    }
}

pub(super) struct Speech {
    pub cfg: S2sConfig,
    pub output: Option<pages::s2s::SpeechOutput>,
    pub source_voice: String,
}

pub(super) struct LiveOutputs {
    pub translations: OutputQueue,
    pub playback: OutputQueue,
}

impl LiveOutputs {
    pub(super) fn new(cancel: &CancellationToken) -> Self {
        Self {
            translations: OutputQueue::new("Translation", 32, cancel.clone()),
            playback: OutputQueue::new("Speech playback", 8, cancel.clone()),
        }
    }
}

pub(super) fn broadcast(s: &AppState, seg: &Segment) {
    let line = seg.translated_text.as_deref().unwrap_or(&seg.text);
    let caption = match seg.input_label() {
        Some(input) => format!("{input} · {line}"),
        None => line.to_string(),
    };
    let _ = s.subtitle_broadcast.send(caption);
}

/// Match UUIDs, never positions. Dual-input audio can insert an earlier row
/// while translation runs. Deleted rows must not be recreated.
pub(super) fn apply_translation(
    s: &mut AppState,
    session: &str,
    segments: &mut [Segment],
    history_ids: &[i64],
    translated: Option<Vec<String>>,
) -> bool {
    let mut visible = false;
    let mut success = false;
    let mut results = translated.unwrap_or_default().into_iter();
    for (seg, &id) in segments.iter_mut().zip(history_ids) {
        for slot in &mut s.pending_previews {
            if slot.as_ref().is_some_and(|(id, _)| *id == seg.id) {
                *slot = None;
            }
        }
        let result = results.next().filter(|x| !x.trim().is_empty());
        if let Some(ref value) = result {
            if let Some(row) = s.history.iter_mut().find(|r| {
                r.id == id && r.session_id == session && r.query == seg.text && r.result.is_empty()
            }) {
                row.result = value.clone();
                if let Some(db) = &s.db
                    && let Err(err) = db.finish_history_translation(id, session, &seg.text, value)
                {
                    tracing::warn!("Failed to save live translation: {err}");
                }
            }
        }
        let Some(current) = s
            .live_transcript
            .segments
            .iter_mut()
            .rev()
            .find(|r| r.id == seg.id)
        else {
            continue;
        };
        if current.translation_locked
            || current.text != seg.text
            || current.translated_text.is_some()
        {
            continue;
        }
        visible = true;
        success |= result.is_some();
        current.translated_text = result.clone();
        seg.translated_text = result;
        broadcast(s, seg);
    }
    if success {
        s.play_sound("translation_complete");
    } else if visible {
        s.set_notice(
            InfoSeverity::Warning,
            "Translation unavailable. The original transcript was saved.",
        );
    }
    s.notify_ui();
    visible
}

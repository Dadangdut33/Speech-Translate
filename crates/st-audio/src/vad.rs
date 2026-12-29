use st_core::VadConfig;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
/// Exact frame length expected by Silero VAD v5 at 16 kHz (32ms) — prevents #96!
pub const VAD_FRAME_SAMPLES: usize = 512;

#[derive(Debug, Clone, Copy)]
pub struct VadFrameResult {
    pub rms_db: f32,
    pub speech_probability: f32,
    pub is_speech: bool,
}

/// A stateful probability estimator owned by one audio stream.
pub type VoiceDetector = Box<dyn FnMut(&[f32]) -> Result<f32, String> + Send>;

/// Buffers arbitrary incoming 16kHz PCM chunks into exact 512-sample frames,
/// applies VAD gating + hangover, and emits speech segments ready for ASR.
pub struct SpeechSegmenter {
    cfg: VadConfig,
    detector: Option<VoiceDetector>,
    pending_frame: Vec<f32>,
    speech_buffer: Vec<f32>,
    in_speech: bool,
    silence_frames: usize,
    speech_frames: usize,
    samples_since_partial: usize,
    elapsed_samples: u64,
    segment_start_ms: u64,
}

impl SpeechSegmenter {
    pub fn new(cfg: VadConfig) -> Self {
        Self {
            cfg,
            detector: None,
            pending_frame: Vec::with_capacity(VAD_FRAME_SAMPLES * 2),
            speech_buffer: Vec::with_capacity(TARGET_SAMPLE_RATE as usize * 15),
            in_speech: false,
            silence_frames: 0,
            speech_frames: 0,
            samples_since_partial: 0,
            elapsed_samples: 0,
            segment_start_ms: 0,
        }
    }

    pub fn set_detector(&mut self, detector: Option<VoiceDetector>) {
        self.detector = detector;
    }

    pub fn update_config(&mut self, cfg: VadConfig) {
        self.cfg = cfg;
    }

    /// Push mono 16kHz f32 samples; returns `(latest_metrics, completed_segments)`.
    pub fn push_samples(
        &mut self,
        samples: &[f32],
    ) -> (Option<VadFrameResult>, Vec<(u64, u64, Vec<f32>)>) {
        self.pending_frame.extend_from_slice(samples);
        let mut latest = None;
        let mut emitted = Vec::new();

        let frame_ms = (VAD_FRAME_SAMPLES as f32 / TARGET_SAMPLE_RATE as f32) * 1000.0;
        let min_silence_frames =
            ((self.cfg.min_silence_ms as f32 / frame_ms).ceil() as usize).max(1);
        let min_speech_frames = ((self.cfg.min_speech_ms as f32 / frame_ms).ceil() as usize).max(1);
        let max_samples = (self.cfg.max_segment_secs.max(2) as usize) * TARGET_SAMPLE_RATE as usize;

        while self.pending_frame.len() >= VAD_FRAME_SAMPLES {
            let frame: Vec<f32> = self.pending_frame.drain(..VAD_FRAME_SAMPLES).collect();
            let frame_start_ms = (self.elapsed_samples * 1000) / TARGET_SAMPLE_RATE as u64;
            self.elapsed_samples += VAD_FRAME_SAMPLES as u64;

            let rms_db = compute_rms_db(&frame);
            let energy = db_to_speech_prob(rms_db, self.cfg.energy_gate_db);
            let prob = match &mut self.detector {
                Some(detector) if self.cfg.enabled => match detector(&frame) {
                    Ok(score) => score,
                    Err(error) => {
                        tracing::warn!(%error, "Silero failed, using energy-based speech detection");
                        self.detector = None;
                        energy
                    }
                },
                _ => energy,
            };
            let is_speech = !self.cfg.enabled || prob >= self.cfg.threshold;
            latest = Some(VadFrameResult {
                rms_db,
                speech_probability: prob,
                is_speech,
            });

            if is_speech {
                if !self.in_speech {
                    self.in_speech = true;
                    self.segment_start_ms = frame_start_ms;
                    self.speech_frames = 0;
                }
                self.silence_frames = 0;
                self.speech_frames += 1;
                self.speech_buffer.extend_from_slice(&frame);
                self.samples_since_partial += frame.len();

                if self.speech_buffer.len() >= max_samples {
                    let end_ms = (self.elapsed_samples * 1000) / TARGET_SAMPLE_RATE as u64;
                    let pcm = std::mem::take(&mut self.speech_buffer);
                    emitted.push((self.segment_start_ms, end_ms, pcm));
                    self.segment_start_ms = end_ms;
                    self.speech_frames = 0;
                    self.samples_since_partial = 0;
                }
            } else if self.in_speech {
                self.silence_frames += 1;
                self.speech_buffer.extend_from_slice(&frame);
                self.samples_since_partial += frame.len();
                if self.silence_frames >= min_silence_frames {
                    let end_ms = (self.elapsed_samples * 1000) / TARGET_SAMPLE_RATE as u64;
                    let pcm = std::mem::take(&mut self.speech_buffer);
                    if self.speech_frames >= min_speech_frames {
                        emitted.push((self.segment_start_ms, end_ms, pcm));
                    }
                    self.in_speech = false;
                    self.silence_frames = 0;
                    self.speech_frames = 0;
                    self.samples_since_partial = 0;
                }
            }
        }

        (latest, emitted)
    }

    /// Returns a rolling PCM snapshot of the current in-progress utterance for true live
    /// streaming predictions BEFORE the speaker pauses. Never clears the utterance buffer.
    pub fn take_partial_snapshot(
        &mut self,
        min_speech_ms: u32,
        interval_ms: u32,
        max_window_secs: u32,
    ) -> Option<(u64, u64, Vec<f32>)> {
        if !self.in_speech {
            return None;
        }
        let min_samples = (min_speech_ms as usize * TARGET_SAMPLE_RATE as usize) / 1000;
        // A short sound discarded by VAD will never have a final segment to clear
        // its preview. Wait for enough voiced frames before the first prediction.
        if self.speech_frames * VAD_FRAME_SAMPLES
            < self.cfg.min_speech_ms as usize * (TARGET_SAMPLE_RATE as usize / 1000)
        {
            return None;
        }
        let interval_samples = st_core::config::stream_interval_ms(interval_ms) as usize
            * (TARGET_SAMPLE_RATE as usize / 1000);
        if self.speech_buffer.len() < min_samples || self.samples_since_partial < interval_samples {
            return None;
        }
        self.samples_since_partial = 0;
        let max_samples = (max_window_secs.max(2) as usize) * TARGET_SAMPLE_RATE as usize;
        let start_idx = self.speech_buffer.len().saturating_sub(max_samples);
        let end_ms = (self.elapsed_samples * 1000) / TARGET_SAMPLE_RATE as u64;
        Some((
            self.segment_start_ms,
            end_ms,
            self.speech_buffer[start_idx..].to_vec(),
        ))
    }

    /// Flush any remaining buffered speech on stop.
    pub fn flush(&mut self) -> Option<(u64, u64, Vec<f32>)> {
        self.samples_since_partial = 0;
        if self.speech_buffer.len() >= TARGET_SAMPLE_RATE as usize / 4 {
            let end_ms = (self.elapsed_samples * 1000) / TARGET_SAMPLE_RATE as u64;
            let pcm = std::mem::take(&mut self.speech_buffer);
            self.in_speech = false;
            return Some((self.segment_start_ms, end_ms, pcm));
        }
        self.speech_buffer.clear();
        self.in_speech = false;
        None
    }
}

/// Split an entire decoded 16kHz audio file on silence boundaries (WhisperX-style VAD chunking).
pub fn segment_decoded_audio(pcm_16khz: &[f32], cfg: VadConfig) -> Vec<(u64, u64, Vec<f32>)> {
    segment_with_detector(pcm_16khz, cfg, None)
}

pub fn segment_with_detector(
    pcm_16khz: &[f32],
    cfg: VadConfig,
    detector: Option<VoiceDetector>,
) -> Vec<(u64, u64, Vec<f32>)> {
    let mut seg = SpeechSegmenter::new(cfg);
    seg.set_detector(detector);
    // Keep the pending frame buffer small even for hour-long recordings.
    let mut chunks = Vec::new();
    for block in pcm_16khz.chunks(VAD_FRAME_SAMPLES * 16) {
        chunks.extend(seg.push_samples(block).1);
    }
    if let Some(rem) = seg.flush() {
        chunks.push(rem);
    }
    if seg.detector.is_none() && chunks.is_empty() && !pcm_16khz.is_empty() {
        let dur_ms = (pcm_16khz.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64;
        chunks.push((0, dur_ms, pcm_16khz.to_vec()));
    }
    chunks
}

pub fn compute_rms_db(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -90.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    let rms = (sum_sq / samples.len() as f32).sqrt();
    if rms <= 1e-6 {
        -90.0
    } else {
        (20.0 * rms.log10()).clamp(-90.0, 0.0)
    }
}

fn db_to_speech_prob(rms_db: f32, gate_db: f32) -> f32 {
    let delta = rms_db - gate_db;
    1.0 / (1.0 + (-delta / 6.0).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detector_can_reject_loud_noise_and_degrade_to_energy_after_failure() {
        let noise = vec![0.75; VAD_FRAME_SAMPLES * 24];
        let chunks =
            segment_with_detector(&noise, VadConfig::default(), Some(Box::new(|_| Ok(0.))));
        assert!(chunks.is_empty());
        let fallback = segment_with_detector(
            &noise,
            VadConfig::default(),
            Some(Box::new(|_| Err("invalid graph".into()))),
        );
        assert_eq!(
            fallback,
            segment_decoded_audio(&noise, VadConfig::default())
        );
        assert_eq!(fallback.len(), 1);
    }

    #[test]
    fn handles_arbitrary_short_chunks_without_crashing() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        // Feed tiny 128-sample chunks (which crashed Silero VAD in v1 #96!)
        for _ in 0..80 {
            let loud = vec![0.25f32; 128];
            let _ = seg.push_samples(&loud);
        }
        let mut emitted = Vec::new();
        for _ in 0..80 {
            let quiet = vec![0.0f32; 128];
            let (_, mut out) = seg.push_samples(&quiet);
            emitted.append(&mut out);
        }
        assert!(!emitted.is_empty());
    }

    #[test]
    fn short_preview_intervals_follow_audio_frames_after_voice_confirmation() {
        let mut seg = SpeechSegmenter::new(VadConfig {
            min_speech_ms: 300,
            ..Default::default()
        });
        let mut times = Vec::new();
        for _ in 0..24 {
            seg.push_samples(&[0.25; VAD_FRAME_SAMPLES]);
            if let Some((_, end, _)) = seg.take_partial_snapshot(150, 150, 6) {
                times.push(end);
            }
        }
        assert_eq!(times, [320, 480, 640]);
    }

    #[test]
    fn emits_rolling_partial_snapshots_during_continuous_speech() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let loud = vec![0.25f32; 512];
        let mut partials = 0usize;
        // Feed ~2 seconds of continuous speech without silence
        for _ in 0..64 {
            let (_, emitted) = seg.push_samples(&loud);
            assert!(
                emitted.is_empty(),
                "continuous speech should not finalize early"
            );
            if seg.take_partial_snapshot(400, 600, 6).is_some() {
                partials += 1;
            }
        }
        assert!(
            partials >= 2,
            "expected multiple streaming partial snapshots, got {partials}"
        );
    }
}

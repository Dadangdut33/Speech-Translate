/// Lightweight online speaker clusterer for real-time and batch diarization (#72, #94).
/// Accepts normalized speaker embedding vectors (from neural speaker embeddings or our built-in
/// voiced-frame formant + pitch voiceprint) and assigns stable `SPEAKER_00`, `SPEAKER_01`, ...
/// labels via online cosine similarity clustering.
#[derive(Debug, Clone)]
pub struct OnlineSpeakerClusterer {
    centroids: Vec<(String, Vec<f32>, usize)>,
    similarity_threshold: f32,
    max_speakers: usize,
    last: Option<usize>,
}

impl OnlineSpeakerClusterer {
    pub fn new(similarity_threshold: f32, max_speakers: usize) -> Self {
        Self {
            centroids: Vec::new(),
            similarity_threshold: similarity_threshold.clamp(0.1, 0.99),
            max_speakers: max_speakers.max(1),
            last: None,
        }
    }

    pub fn reset(&mut self) {
        self.centroids.clear();
        self.last = None;
    }

    /// Assign an incoming audio segment's embedding to an existing or newly created speaker ID.
    pub fn assign(&mut self, embedding: &[f32]) -> String {
        self.assign_turn(embedding, false)
    }

    /// A sustained Pyannote change rules out the immediately preceding
    /// speaker. Keep matching earlier speakers by their acoustic signatures.
    pub fn assign_turn(&mut self, embedding: &[f32], changed: bool) -> String {
        if embedding.is_empty() {
            return "SPEAKER_00".into();
        }
        let norm_emb = l2_normalize(embedding);

        let mut best_idx = None;
        let mut best_sim = -1.0f32;
        for (idx, (_, centroid, _)) in self.centroids.iter().enumerate() {
            if changed && self.max_speakers > 1 && Some(idx) == self.last {
                continue;
            }
            let sim = cosine_similarity(&norm_emb, centroid);
            if sim > best_sim {
                best_sim = sim;
                best_idx = Some(idx);
            }
        }

        if let Some(idx) = best_idx {
            if best_sim >= self.similarity_threshold || self.centroids.len() >= self.max_speakers {
                let (id, centroid, count) = &mut self.centroids[idx];
                *count += 1;
                let w = 1.0 / *count as f32;
                for (c, &v) in centroid.iter_mut().zip(norm_emb.iter()) {
                    *c = *c * (1.0 - w) + v * w;
                }
                *centroid = l2_normalize(centroid);
                self.last = Some(idx);
                return id.clone();
            }
        }

        let id = format!("SPEAKER_{:02}", self.centroids.len());
        self.last = Some(self.centroids.len());
        self.centroids.push((id.clone(), norm_emb, 1));
        id
    }

    /// Compute a speaker embedding vector for the selected diarization method.
    pub fn signature_for_method(method: st_core::DiarizationMethod, pcm_16khz: &[f32]) -> Vec<f32> {
        match method {
            st_core::DiarizationMethod::Classic => Self::classic_acoustic_signature(pcm_16khz),
            st_core::DiarizationMethod::Auto | st_core::DiarizationMethod::Voiceprint => {
                Self::voiceprint_signature(pcm_16khz)
            }
        }
    }

    /// Previous fast spectral-centroid / zero-crossing / RMS acoustic proxy vector — lightweight
    /// 4-feature matcher preserved for users who prefer the original diarization behavior.
    pub fn classic_acoustic_signature(pcm_16khz: &[f32]) -> Vec<f32> {
        if pcm_16khz.len() < 256 {
            return vec![1.0, 0.0, 0.0, 0.0];
        }
        let mut zcr = 0.0f32;
        let mut energy = 0.0f32;
        let mut diff_energy = 0.0f32;
        for w in pcm_16khz.windows(2) {
            if (w[0] >= 0.0) != (w[1] >= 0.0) {
                zcr += 1.0;
            }
            energy += w[0] * w[0];
            let d = w[1] - w[0];
            diff_energy += d * d;
        }
        let n = pcm_16khz.len() as f32;
        let rms = (energy / n).sqrt();
        let hf_ratio = (diff_energy / (energy + 1e-6)).sqrt();
        l2_normalize(&[zcr / n, rms, hf_ratio, 0.25])
    }

    /// Alias for `voiceprint_signature` (default built-in speaker signature).
    pub fn quick_acoustic_signature(pcm_16khz: &[f32]) -> Vec<f32> {
        Self::voiceprint_signature(pcm_16khz)
    }

    /// Pure-Rust voiced-frame formant + pitch (F0) acoustic voiceprint at 16 kHz.
    /// Mean-centers log-band energies across 8 logarithmic vocal bands so volume changes
    /// cancel out while distinct vocal tracts and pitches cleanly separate below the default
    /// `0.82` cosine threshold without requiring external ONNX speaker weights.
    pub fn voiceprint_signature(pcm_16khz: &[f32]) -> Vec<f32> {
        const SR: f32 = 16_000.0;
        const FRAME: usize = 512;
        const HOP: usize = 256;
        // 8 log-spaced center frequencies spanning vocal pitch & F1..F4 formants.
        const BANDS_HZ: [f32; 8] = [110.0, 200.0, 350.0, 620.0, 1050.0, 1750.0, 2850.0, 4400.0];
        if pcm_16khz.len() < FRAME {
            return vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        }

        // Precompute Goertzel coefficients and Hann window for the 512-sample frame.
        let mut coeffs = [0.0f32; 8];
        for (i, &hz) in BANDS_HZ.iter().enumerate() {
            let omega = 2.0 * std::f32::consts::PI * hz / SR;
            coeffs[i] = 2.0 * omega.cos();
        }
        let mut hann = [0.0f32; FRAME];
        for (i, h) in hann.iter_mut().enumerate() {
            *h = 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (FRAME - 1) as f32).cos());
        }

        // Determine clip peak frame energy so we focus on voiced frames and skip silence.
        let mut max_frame_energy = 0.0f32;
        for start in (0..=pcm_16khz.len() - FRAME).step_by(HOP) {
            let e: f32 = pcm_16khz[start..start + FRAME].iter().map(|&s| s * s).sum();
            if e > max_frame_energy {
                max_frame_energy = e;
            }
        }
        let energy_floor = (max_frame_energy * 0.04).max(1e-5);

        let mut band_sum = [0.0f64; 8];
        let mut pitch_sum = 0.0f64;
        let mut pitch_frames = 0usize;
        let mut zcr_sum = 0.0f64;
        let mut voiced_frames = 0usize;

        let mut windowed = [0.0f32; FRAME];
        // Stride longer clips to cap CPU time at ~120 frames (~4 seconds of dense sampling).
        let total_frames = (pcm_16khz.len() - FRAME) / HOP + 1;
        let frame_step = (total_frames / 120).max(1);

        for (frame_idx, start) in (0..=pcm_16khz.len() - FRAME).step_by(HOP).enumerate() {
            if frame_idx % frame_step != 0 {
                continue;
            }
            let slice = &pcm_16khz[start..start + FRAME];
            let frame_e: f32 = slice.iter().map(|&s| s * s).sum();
            if frame_e < energy_floor {
                continue;
            }

            let mut zcr = 0u32;
            for i in 0..FRAME {
                windowed[i] = slice[i] * hann[i];
                if i > 0 && (slice[i] >= 0.0) != (slice[i - 1] >= 0.0) {
                    zcr += 1;
                }
            }
            voiced_frames += 1;
            zcr_sum += zcr as f64 / FRAME as f64;

            for (b, &coeff) in coeffs.iter().enumerate() {
                let mut s1 = 0.0f32;
                let mut s2 = 0.0f32;
                for &x in &windowed {
                    let s0 = x + coeff * s1 - s2;
                    s2 = s1;
                    s1 = s0;
                }
                let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
                band_sum[b] += (power as f64 + 1e-9).ln();
            }

            // Autocorrelation F0 estimate in 75 Hz..355 Hz (lags 45..=213 at 16 kHz).
            let mut best_lag = 0usize;
            let mut best_corr = 0.0f32;
            let r0 = frame_e.max(1e-8);
            for lag in (45..=213).step_by(2) {
                let mut acc = 0.0f32;
                for i in 0..(FRAME - lag) {
                    acc += slice[i] * slice[i + lag];
                }
                let norm = acc / r0;
                if norm > best_corr {
                    best_corr = norm;
                    best_lag = lag;
                }
            }
            if best_lag > 0 && best_corr >= 0.28 {
                let f0_hz = SR / best_lag as f32;
                // Map log2(f0) centered around 165 Hz into roughly -1.5..+1.5.
                pitch_sum += ((f0_hz / 165.0).log2() as f64) * 2.2;
                pitch_frames += 1;
            }
        }

        if voiced_frames == 0 {
            return vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        }

        let inv = 1.0 / voiced_frames as f64;
        let mut bands = [0.0f32; 8];
        let mut mean = 0.0f64;
        for (i, &sum) in band_sum.iter().enumerate() {
            let v = sum * inv;
            bands[i] = v as f32;
            mean += v;
        }
        mean /= 8.0;

        // Mean-center spectral bands (volume-invariant vocal tract shape) + centered pitch + ZCR.
        let mut feat = Vec::with_capacity(10);
        for &b in &bands {
            feat.push(b - mean as f32);
        }
        let pitch_feat = if pitch_frames > 0 {
            (pitch_sum / pitch_frames as f64) as f32
        } else {
            0.0
        };
        let zcr_feat = ((zcr_sum * inv) as f32 - 0.12) * 8.0;
        feat.push(pitch_feat);
        feat.push(zcr_feat);
        l2_normalize(&feat)
    }
}

fn l2_normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm <= 1e-8 {
        return v.to_vec();
    }
    v.iter().map(|x| x / norm).collect()
}

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_distinguish_similar_voices_and_respect_the_speaker_limit() {
        let mut c = OnlineSpeakerClusterer::new(0.8, 2);
        let voice = [1., 0.];
        let a = c.assign(&voice);
        assert_ne!(a, c.assign_turn(&voice, true));
        assert_eq!(a, c.assign_turn(&voice, true));
        let mut one = OnlineSpeakerClusterer::new(0.8, 1);
        assert_eq!(one.assign(&voice), one.assign_turn(&voice, true));
    }

    #[test]
    fn clusters_distinct_speakers() {
        let mut c = OnlineSpeakerClusterer::new(0.8, 4);
        let s1 = c.assign(&[1.0, 0.0, 0.0]);
        let s1_again = c.assign(&[0.98, 0.05, 0.0]);
        let s2 = c.assign(&[0.0, 1.0, 0.0]);
        assert_eq!(s1, "SPEAKER_00");
        assert_eq!(s1_again, "SPEAKER_00");
        assert_eq!(s2, "SPEAKER_01");
    }

    fn synth_voice(f0_hz: f32, formant_hz: f32, gain: f32, secs: f32) -> Vec<f32> {
        let n = (16_000.0 * secs) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                let base = (2.0 * std::f32::consts::PI * f0_hz * t).sin()
                    + 0.6 * (2.0 * std::f32::consts::PI * f0_hz * 2.0 * t).sin()
                    + 0.8 * (2.0 * std::f32::consts::PI * formant_hz * t).sin();
                base * gain * 0.25
            })
            .collect()
    }

    #[test]
    fn acoustic_voiceprint_separates_distinct_voices_and_ignores_volume() {
        let mut clusterer = OnlineSpeakerClusterer::new(0.82, 6);
        let low_loud = synth_voice(115.0, 580.0, 0.9, 1.2);
        let low_quiet = synth_voice(115.0, 580.0, 0.25, 1.2);
        let high_voice = synth_voice(225.0, 1850.0, 0.7, 1.2);

        let a1 = clusterer.assign(&OnlineSpeakerClusterer::quick_acoustic_signature(&low_loud));
        let a2 = clusterer.assign(&OnlineSpeakerClusterer::quick_acoustic_signature(
            &low_quiet,
        ));
        let b1 = clusterer.assign(&OnlineSpeakerClusterer::quick_acoustic_signature(
            &high_voice,
        ));

        assert_eq!(a1, "SPEAKER_00");
        assert_eq!(a2, "SPEAKER_00", "same voice at lower volume must match");
        assert_eq!(
            b1, "SPEAKER_01",
            "different voice must create a new speaker"
        );

        let classic_low = OnlineSpeakerClusterer::signature_for_method(
            st_core::DiarizationMethod::Classic,
            &low_loud,
        );
        let classic_high = OnlineSpeakerClusterer::signature_for_method(
            st_core::DiarizationMethod::Classic,
            &high_voice,
        );
        assert_eq!(classic_low.len(), 4);
        assert_eq!(classic_high.len(), 4);
        assert!(
            (classic_low.iter().map(|x| x * x).sum::<f32>().sqrt() - 1.0).abs() < 1e-4,
            "classic signature must be L2-normalized"
        );
    }
}

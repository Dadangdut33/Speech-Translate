use st_core::VoicePreprocessingConfig;

/// Real-time mono 16 kHz voice preprocessor tailored for ASR accuracy.
///
/// Pipeline (zero external DSP crates, allocation-free per sample):
/// 1. Input gain trim (`input_gain_db`)
/// 2. 2nd-order Butterworth high-pass filter (`high_pass_hz`) removing DC offset, AC hum, and desk rumble
/// 3. Adaptive noise-floor estimator + soft downward noise suppressor (`noise_suppression_strength`)
/// 4. Gentle AGC normalizing quiet voices toward `target_rms_db` without pumping pure silence
/// 5. Soft-knee peak limiter preventing digital clipping before Whisper / ONNX inference
pub struct VoicePreprocessor {
    cfg: VoicePreprocessingConfig,
    sample_rate: f32,
    // Biquad high-pass filter state (Direct Form II transposed)
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
    // Adaptive noise suppression / floor tracking
    noise_floor_db: f32,
    ns_gain: f32,
    // Gentle AGC state
    agc_gain_db: f32,
    // Live meter snapshots
    last_raw_rms_db: f32,
    last_out_rms_db: f32,
    last_peak_db: f32,
    peak_hold_db: f32,
    initialized_floor: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PreprocessFrameMetrics {
    pub raw_rms_db: f32,
    pub processed_rms_db: f32,
    pub peak_db: f32,
    pub peak_hold_db: f32,
    pub noise_floor_db: f32,
    pub gain_applied_db: f32,
}

impl VoicePreprocessor {
    pub fn new(cfg: VoicePreprocessingConfig, sample_rate: u32) -> Self {
        let sr = (sample_rate as f32).max(8_000.0);
        let (b0, b1, b2, a1, a2) =
            butterworth_highpass_coeffs(cfg.high_pass_hz.clamp(30.0, 300.0), sr);
        Self {
            cfg,
            sample_rate: sr,
            b0,
            b1,
            b2,
            a1,
            a2,
            z1: 0.0,
            z2: 0.0,
            noise_floor_db: -60.0,
            ns_gain: 1.0,
            agc_gain_db: 0.0,
            last_raw_rms_db: -90.0,
            last_out_rms_db: -90.0,
            last_peak_db: -90.0,
            peak_hold_db: -90.0,
            initialized_floor: false,
        }
    }

    pub fn update_config(&mut self, cfg: VoicePreprocessingConfig) {
        let cutoff_changed = (self.cfg.high_pass_hz - cfg.high_pass_hz).abs() > 0.5;
        self.cfg = cfg;
        if cutoff_changed {
            let (b0, b1, b2, a1, a2) = butterworth_highpass_coeffs(
                self.cfg.high_pass_hz.clamp(30.0, 300.0),
                self.sample_rate,
            );
            self.b0 = b0;
            self.b1 = b1;
            self.b2 = b2;
            self.a1 = a1;
            self.a2 = a2;
        }
    }

    pub fn noise_floor_db(&self) -> f32 {
        self.noise_floor_db
    }

    /// Process a chunk of mono 16 kHz PCM in-place and return live metering diagnostics.
    pub fn process_in_place(&mut self, samples: &mut [f32]) -> PreprocessFrameMetrics {
        if samples.is_empty() {
            return PreprocessFrameMetrics {
                raw_rms_db: self.last_raw_rms_db,
                processed_rms_db: self.last_out_rms_db,
                peak_db: self.last_peak_db,
                peak_hold_db: self.peak_hold_db,
                noise_floor_db: self.noise_floor_db,
                gain_applied_db: self.agc_gain_db + self.cfg.input_gain_db,
            };
        }

        let raw_rms = rms_of(samples);
        let raw_rms_db = linear_to_db(raw_rms);

        if !self.cfg.enabled {
            let peak = peak_of(samples);
            let peak_db = linear_to_db(peak);
            self.update_floor_estimate(raw_rms_db);
            self.peak_hold_db = (self.peak_hold_db - 0.35).max(peak_db).clamp(-90.0, 0.0);
            self.last_raw_rms_db = raw_rms_db;
            self.last_out_rms_db = raw_rms_db;
            self.last_peak_db = peak_db;
            return PreprocessFrameMetrics {
                raw_rms_db,
                processed_rms_db: raw_rms_db,
                peak_db,
                peak_hold_db: self.peak_hold_db,
                noise_floor_db: self.noise_floor_db,
                gain_applied_db: 0.0,
            };
        }

        // 1) Preamp trim + 2) Biquad high-pass filter
        let trim_lin = db_to_linear(self.cfg.input_gain_db.clamp(-18.0, 24.0));
        if self.cfg.high_pass_enabled {
            for s in samples.iter_mut() {
                let x = *s * trim_lin;
                let y = self.b0 * x + self.z1;
                self.z1 = self.b1 * x - self.a1 * y + self.z2;
                self.z2 = self.b2 * x - self.a2 * y;
                *s = if y.is_finite() { y } else { 0.0 };
            }
        } else if (trim_lin - 1.0).abs() > 1e-3 {
            for s in samples.iter_mut() {
                *s *= trim_lin;
            }
        }

        let post_hp_rms_db = linear_to_db(rms_of(samples));
        self.update_floor_estimate(post_hp_rms_db);

        // 3) Adaptive noise suppression (soft downward expander / gate near noise floor)
        let mut applied_ns_gain = 1.0_f32;
        if self.cfg.noise_suppression_enabled {
            let strength = self.cfg.noise_suppression_strength.clamp(0.0, 1.0);
            let max_atten_db = 24.0 * strength;
            let snr_db = post_hp_rms_db - self.noise_floor_db;
            let target_gain = if snr_db <= 2.0 {
                db_to_linear(-max_atten_db)
            } else if snr_db >= 11.0 {
                1.0
            } else {
                // Smooth cubic fade between ambient floor and clear voice
                let frac = ((snr_db - 2.0) / 9.0).clamp(0.0, 1.0);
                let curve = frac * frac * (3.0 - 2.0 * frac);
                db_to_linear(-max_atten_db * (1.0 - curve))
            };
            let coeff = if target_gain > self.ns_gain {
                0.45
            } else {
                0.14
            };
            self.ns_gain += (target_gain - self.ns_gain) * coeff;
            applied_ns_gain = self.ns_gain;
        } else {
            self.ns_gain = 1.0;
        }

        // 4) Gentle AGC toward target RMS (only engages above the noise floor so silence stays quiet)
        if self.cfg.auto_gain_enabled {
            let target_db = self.cfg.target_rms_db.clamp(-36.0, -10.0);
            let gate_db = self.cfg.voice_threshold_db.clamp(-70.0, -10.0);
            let above_floor = post_hp_rms_db > (self.noise_floor_db + 7.0).max(gate_db - 3.0);
            let desired_gain_db = if above_floor && post_hp_rms_db > -65.0 {
                (target_db - post_hp_rms_db).clamp(-6.0, 14.0)
            } else {
                // Drift gently back toward unity when silent
                0.0
            };
            let alpha = if desired_gain_db > self.agc_gain_db {
                0.08
            } else {
                0.20
            };
            self.agc_gain_db += (desired_gain_db - self.agc_gain_db) * alpha;
        } else {
            self.agc_gain_db = 0.0;
        }

        let total_lin = applied_ns_gain * db_to_linear(self.agc_gain_db);
        let mut peak = 0.0_f32;
        let mut sum_sq = 0.0_f32;
        for s in samples.iter_mut() {
            let mut y = *s * total_lin;
            // 5) Soft-knee peak limiter keeping output safely inside [-0.98, 0.98]
            let ay = y.abs();
            if ay > 0.85 {
                let excess = (ay - 0.85) / 0.13;
                y = y.signum() * (0.85 + 0.13 * excess.tanh());
            }
            if !y.is_finite() {
                y = 0.0;
            }
            *s = y;
            let ap = y.abs();
            if ap > peak {
                peak = ap;
            }
            sum_sq += y * y;
        }

        let out_rms_db = linear_to_db((sum_sq / samples.len() as f32).sqrt());
        let peak_db = linear_to_db(peak);
        self.peak_hold_db = (self.peak_hold_db - 0.35).max(peak_db).clamp(-90.0, 0.0);
        self.last_raw_rms_db = raw_rms_db;
        self.last_out_rms_db = out_rms_db;
        self.last_peak_db = peak_db;

        PreprocessFrameMetrics {
            raw_rms_db,
            processed_rms_db: out_rms_db,
            peak_db,
            peak_hold_db: self.peak_hold_db,
            noise_floor_db: self.noise_floor_db,
            gain_applied_db: self.cfg.input_gain_db + self.agc_gain_db,
        }
    }

    /// Process a full decoded batch buffer in 32 ms frames so batch ASR benefits identically.
    pub fn process_buffer(&mut self, samples: &mut [f32]) {
        const FRAME: usize = 512;
        for chunk in samples.chunks_mut(FRAME) {
            let _ = self.process_in_place(chunk);
        }
    }

    fn update_floor_estimate(&mut self, rms_db: f32) {
        if !rms_db.is_finite() {
            return;
        }
        let clamped = rms_db.clamp(-85.0, -5.0);
        if !self.initialized_floor {
            self.noise_floor_db = clamped.min(-35.0);
            self.initialized_floor = true;
            return;
        }
        // Track downward quickly (captures true quiet gaps) and upward very slowly (ignores speech).
        if clamped < self.noise_floor_db {
            self.noise_floor_db += (clamped - self.noise_floor_db) * 0.25;
        } else if clamped < self.noise_floor_db + 14.0 {
            self.noise_floor_db += (clamped - self.noise_floor_db) * 0.015;
        }
    }
}

fn butterworth_highpass_coeffs(cutoff_hz: f32, sample_rate: f32) -> (f32, f32, f32, f32, f32) {
    let w0 = 2.0 * std::f32::consts::PI * cutoff_hz / sample_rate;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = sin_w0 / std::f32::consts::SQRT_2; // Butterworth Q = 1/sqrt(2)
    let a0 = 1.0 + alpha;
    let b0 = ((1.0 + cos_w0) * 0.5) / a0;
    let b1 = (-(1.0 + cos_w0)) / a0;
    let b2 = ((1.0 + cos_w0) * 0.5) / a0;
    let a1 = (-2.0 * cos_w0) / a0;
    let a2 = (1.0 - alpha) / a0;
    (b0, b1, b2, a1, a2)
}

#[inline]
fn rms_of(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

#[inline]
fn peak_of(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()))
}

#[inline]
fn linear_to_db(v: f32) -> f32 {
    if v <= 1e-6 || !v.is_finite() {
        -90.0
    } else {
        (20.0 * v.log10()).clamp(-90.0, 0.0)
    }
}

#[inline]
fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highpass_attenuates_dc_offset_and_sub_bass_rumble() {
        let mut cfg = VoicePreprocessingConfig::default();
        cfg.auto_gain_enabled = false;
        cfg.noise_suppression_enabled = false;
        cfg.high_pass_enabled = true;
        cfg.high_pass_hz = 100.0;
        let mut dsp = VoicePreprocessor::new(cfg, 16_000);
        // 20 Hz rumble + DC offset
        let mut buf: Vec<f32> = (0..4096)
            .map(|i| 0.35 + 0.25 * (2.0 * std::f32::consts::PI * 20.0 * i as f32 / 16_000.0).sin())
            .collect();
        let before = rms_of(&buf[2048..]);
        dsp.process_buffer(&mut buf);
        let after = rms_of(&buf[2048..]);
        assert!(
            after < before * 0.2,
            "Expected rumble attenuated: {before} -> {after}"
        );
    }

    #[test]
    fn noise_suppression_attenuates_low_steady_noise_and_limiter_caps_peaks() {
        let cfg = VoicePreprocessingConfig {
            enabled: true,
            noise_suppression_enabled: true,
            noise_suppression_strength: 0.9,
            high_pass_enabled: false,
            auto_gain_enabled: true,
            input_gain_db: 0.0,
            ..Default::default()
        };
        let mut dsp = VoicePreprocessor::new(cfg, 16_000);
        let mut floor_rms = -90.0;
        for _ in 0..20 {
            let mut noise = vec![0.004_f32; 512];
            for (i, s) in noise.iter_mut().enumerate() {
                *s *= if i % 2 == 0 { 1.0 } else { -1.0 };
            }
            floor_rms = dsp.process_in_place(&mut noise).processed_rms_db;
        }
        assert!(
            floor_rms < -52.0,
            "Expected steady noise floor suppressed, got {floor_rms} dB"
        );

        let mut loud = vec![1.8_f32; 512];
        let m = dsp.process_in_place(&mut loud);
        assert!(loud.iter().all(|s| s.is_finite() && s.abs() <= 0.99));
        assert!(m.peak_db <= 0.0);
    }
}

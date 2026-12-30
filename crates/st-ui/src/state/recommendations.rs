//! Ephemeral measurements only. Never retain speech, text or prompts.
use st_models::{RuntimeAccelerator, TelemetrySnapshot, telemetry::LoadSample};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct RecommendationData {
    pub sample: Option<(Instant, LoadSample)>,
    pub checking: bool,
    pub failed: bool,
    pub keep_gpu_free: bool,
    pub live: LiveTimings,
}

impl RecommendationData {
    pub fn hardware<'a>(
        &'a self,
        latest: &'a TelemetrySnapshot,
    ) -> (&'a TelemetrySnapshot, Option<u8>) {
        if let Some((at, sample)) = &self.sample
            && at.elapsed() < Duration::from_secs(60)
        {
            (&sample.hardware, Some(sample.cpu_peak))
        } else {
            (latest, None)
        }
    }
}

#[derive(Default)]
pub(crate) struct LiveTimings {
    last: Option<(String, RuntimeAccelerator, String, Instant)>,
    // The first inference can include model initialization. Keep the most
    // recent 12 speech chunks after it. Discard stale or mixed runs.
    recent: VecDeque<(u64, u64)>,
}

pub(crate) struct Pace<'a> {
    pub model: &'a str,
    pub accelerator: &'a RuntimeAccelerator,
    pub chunks: usize,
    pub ratio: f32,
    pub delay_ms: u64,
}

impl Pace<'_> {
    pub fn slow(&self) -> bool {
        self.chunks >= 5 && (self.ratio > 0.65 || self.delay_ms > 1200)
    }
}

impl LiveTimings {
    pub fn record(
        &mut self,
        model: &str,
        accelerator: &RuntimeAccelerator,
        language: &str,
        audio_ms: u64,
        inference_ms: u64,
    ) {
        if audio_ms < 500 || inference_ms == 0 {
            return;
        }
        if let Some((id, device, lang, at)) = &mut self.last
            && id == model
            && device == accelerator
            && lang == language
            && at.elapsed() < Duration::from_secs(300)
        {
            *at = Instant::now();
            if self.recent.len() == 12 {
                self.recent.pop_front();
            }
            self.recent.push_back((audio_ms, inference_ms));
        } else {
            self.last = Some((
                model.into(),
                accelerator.clone(),
                language.into(),
                Instant::now(),
            ));
            self.recent.clear();
        }
    }

    pub fn pace(&self, language: &str) -> Option<Pace<'_>> {
        let (model, accelerator, lang, at) = self.last.as_ref()?;
        if at.elapsed() >= Duration::from_secs(300) || lang != language || self.recent.is_empty() {
            return None;
        }
        // Upper quartiles resist single outliers but expose repeated delays
        // on short phrases that a duration-weighted mean would obscure.
        let mut ratios: Vec<_> = self
            .recent
            .iter()
            .map(|&(a, t)| t as f32 / a as f32)
            .collect();
        let mut times: Vec<_> = self.recent.iter().map(|&(_, t)| t).collect();
        ratios.sort_by(f32::total_cmp);
        times.sort_unstable();
        let chunks = times.len();
        let i = (3 * chunks).div_ceil(4) - 1;
        Some(Pace {
            model,
            accelerator,
            chunks,
            ratio: ratios[i],
            delay_ms: times[i],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn needs_repeated_delays_and_keeps_device_and_language_separate() {
        let mut timings = LiveTimings::default();
        let cpu = RuntimeAccelerator::Cpu;
        for ms in [6000, 200, 210, 230, 240, 3200] {
            timings.record("a", &cpu, "ja", 1000, ms);
        }
        let pace = timings.pace("ja").unwrap();
        assert_eq!(pace.chunks, 5);
        assert_eq!(pace.delay_ms, 240);
        assert!(!pace.slow());
        assert!(timings.pace("nl").is_none());
        timings.record("a", &cpu, "ja", 1000, 850);
        assert!(timings.pace("ja").unwrap().slow());
        timings.record("a", &RuntimeAccelerator::Cuda, "ja", 1000, 850);
        assert!(timings.pace("ja").is_none());
        for _ in 0..20 {
            timings.record("b", &cpu, "en", 6000, 1400);
        }
        assert_eq!(timings.pace("en").unwrap().chunks, 12);
        assert!(timings.pace("en").unwrap().slow());
    }
}

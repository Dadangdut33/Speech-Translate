use crate::preprocess::VoicePreprocessor;
use crate::vad::{SpeechSegmenter, TARGET_SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use rtrb::RingBuffer;
use st_core::{AudioCaptureMode, VadConfig, VoicePreprocessingConfig};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::mpsc;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("No suitable audio capture device found for mode {0:?}")]
    NoDevice(AudioCaptureMode),
    #[error("Unsupported device stream config: {0}")]
    StreamConfig(String),
    #[error("Failed to build audio stream: {0}")]
    BuildStream(String),
    #[error("Failed to start audio stream: {0}")]
    PlayStream(String),
}

#[derive(Debug, Clone, Copy)]
pub struct AudioCaptureMetrics {
    /// Mic and loopback RMS before attenuation or mixing.
    pub input_db: Option<[f32; 2]>,
    /// Recoverable discontinuities after the first audio packet on either input.
    pub discontinuities: u32,
    pub raw_rms_db: f32,
    pub rms_db: f32,
    pub peak_db: f32,
    pub peak_hold_db: f32,
    pub noise_floor_db: f32,
    pub gain_applied_db: f32,
    pub speech_probability: f32,
    pub is_speech: bool,
    pub is_paused: bool,
    pub is_monitoring: bool,
    pub device_sample_rate: u32,
    pub device_channels: u16,
}

impl Default for AudioCaptureMetrics {
    fn default() -> Self {
        Self {
            input_db: None,
            discontinuities: 0,
            raw_rms_db: -90.0,
            rms_db: -90.0,
            peak_db: -90.0,
            peak_hold_db: -90.0,
            noise_floor_db: -60.0,
            gain_applied_db: 0.0,
            speech_probability: 0.0,
            is_speech: false,
            is_paused: false,
            is_monitoring: false,
            device_sample_rate: 0,
            device_channels: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CapturedSegment {
    pub input_source: Option<AudioCaptureMode>,
    pub start_ms: u64,
    pub end_ms: u64,
    pub pcm_16khz: Vec<f32>,
    /// True for live rolling hypothesis snapshots emitted BEFORE the speaker finishes.
    pub is_partial: bool,
}

/// Active live audio capture stream (Mic or System Loopback).
/// Best-practice real-time architecture: the `cpal` audio callback performs ZERO heap
/// allocations and ZERO mutex locks, pushing mono samples into a lock-free `rtrb` ring
/// buffer drained by a dedicated worker thread.
pub struct AudioCaptureHandle {
    _streams: Vec<Stream>,
    running: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    monitor_only: bool,
    live_cfg: Arc<Mutex<Option<(VoicePreprocessingConfig, VadConfig)>>>,
    streaming_cfg: Arc<Mutex<(bool, u32)>>,
    worker: Option<JoinHandle<()>>,
    pub metrics: Arc<Mutex<AudioCaptureMetrics>>,
    pub device_name: String,
    flush_requested: Arc<AtomicBool>,
}

impl AudioCaptureHandle {
    pub fn start(
        mode: AudioCaptureMode,
        preferred_device_name: Option<&str>,
        loopback: Option<&str>,
        vad_cfg: VadConfig,
        preprocess_cfg: VoicePreprocessingConfig,
        streaming: (bool, u32),
        merge_both: bool,
    ) -> Result<(Self, mpsc::UnboundedReceiver<CapturedSegment>), CaptureError> {
        Self::start_with_detectors(
            mode,
            preferred_device_name,
            loopback,
            vad_cfg,
            preprocess_cfg,
            streaming,
            merge_both,
            [None, None],
        )
    }

    pub fn start_with_detectors(
        mode: AudioCaptureMode,
        preferred_device_name: Option<&str>,
        loopback: Option<&str>,
        vad_cfg: VadConfig,
        preprocess_cfg: VoicePreprocessingConfig,
        streaming: (bool, u32),
        merge_both: bool,
        detectors: [Option<crate::vad::VoiceDetector>; 2],
    ) -> Result<(Self, mpsc::UnboundedReceiver<CapturedSegment>), CaptureError> {
        Self::start_inner(
            mode,
            preferred_device_name,
            loopback,
            vad_cfg,
            preprocess_cfg,
            Some(streaming),
            merge_both,
            detectors,
        )
    }

    /// Opens an audio capture stream purely for real-time dB metering & noise inspection without
    /// emitting speech chunks to ASR.
    pub fn start_monitor(
        mode: AudioCaptureMode,
        preferred_device_name: Option<&str>,
        loopback: Option<&str>,
        vad_cfg: VadConfig,
        preprocess_cfg: VoicePreprocessingConfig,
    ) -> Result<Self, CaptureError> {
        let (handle, _rx) = Self::start_inner(
            mode,
            preferred_device_name,
            loopback,
            vad_cfg,
            preprocess_cfg,
            None,
            true,
            [None, None],
        )?;
        Ok(handle)
    }

    fn start_inner(
        mode: AudioCaptureMode,
        preferred_device_name: Option<&str>,
        loopback: Option<&str>,
        vad_cfg: VadConfig,
        preprocess_cfg: VoicePreprocessingConfig,
        live_streaming: Option<(bool, u32)>,
        merge_both: bool,
        detectors: [Option<crate::vad::VoiceDetector>; 2],
    ) -> Result<(Self, mpsc::UnboundedReceiver<CapturedSegment>), CaptureError> {
        let monitor_only = live_streaming.is_none();
        let (streaming_enabled, streaming_interval_ms) = live_streaming.unwrap_or((false, 850));
        let mixed = mode == AudioCaptureMode::Both;
        let first = if mixed {
            AudioCaptureMode::Microphone
        } else {
            mode
        };
        let (stream, mut source, mut device_name, channels) =
            open_source(first, preferred_device_name)?;
        let mut streams = vec![stream];
        let mut second = if mixed {
            let (other, speaker, name, _) =
                open_source(AudioCaptureMode::SystemLoopback, loopback)?;
            streams.push(other);
            device_name = format!("{device_name} + {name}");
            Some(speaker)
        } else {
            None
        };
        // Do not launch the worker until both endpoints have started successfully.
        for stream in &streams {
            stream
                .play()
                .map_err(|e| CaptureError::PlayStream(e.to_string()))?;
        }
        let metrics = Arc::new(Mutex::new(AudioCaptureMetrics {
            is_monitoring: monitor_only,
            input_db: mixed.then_some([-90.; 2]),
            device_sample_rate: source.rate,
            device_channels: channels,
            ..Default::default()
        }));

        let (segment_tx, segment_rx) = mpsc::unbounded_channel();
        let running = Arc::new(AtomicBool::new(true));
        let paused = Arc::new(AtomicBool::new(false));
        let flush_requested = Arc::new(AtomicBool::new(false));
        let live_cfg: Arc<Mutex<Option<(VoicePreprocessingConfig, VadConfig)>>> =
            Arc::new(Mutex::new(None));
        let streaming_cfg = Arc::new(Mutex::new((
            streaming_enabled,
            st_core::config::stream_interval_ms(streaming_interval_ms),
        )));

        let running_w = Arc::clone(&running);
        let paused_w = Arc::clone(&paused);
        let flush_w = Arc::clone(&flush_requested);
        let metrics_w = Arc::clone(&metrics);
        let live_cfg_w = Arc::clone(&live_cfg);
        let streaming_cfg_w = Arc::clone(&streaming_cfg);
        let worker = std::thread::Builder::new()
            .name("st-audio-vad-worker".into())
            .spawn(move || {
                let split = mixed && !merge_both;
                let mut secondary = split.then(|| {
                    Channel::new(
                        preprocess_cfg.clone(),
                        vad_cfg.clone(),
                        Some(AudioCaptureMode::SystemLoopback),
                        segment_tx.clone(),
                    )
                });
                let mut primary = Channel::new(
                    preprocess_cfg,
                    vad_cfg,
                    split.then_some(AudioCaptureMode::Microphone),
                    segment_tx,
                );
                let [first_detector, second_detector] = detectors;
                primary.vad.set_detector(first_detector);
                if let Some(other) = secondary.as_mut() {
                    other.vad.set_detector(second_detector);
                }
                let mut raw_buf = Vec::with_capacity(4096);
                let mut was_paused = false;
                let mut gaps_since_warning = 0_u32;
                let mut last_warning = None;
                while running_w.load(Ordering::Relaxed) {
                    if let Some((pp, vad)) = live_cfg_w.lock().take() {
                        if let Some(other) = &mut secondary {
                            other.update(pp.clone(), vad.clone());
                        }
                        primary.update(pp, vad);
                    }
                    let paused = paused_w.load(Ordering::Relaxed);
                    if (paused && !was_paused) || flush_w.swap(false, Ordering::Relaxed) {
                        primary.flush();
                        if let Some(other) = &mut secondary {
                            other.flush();
                        }
                    }
                    was_paused = paused;
                    let mut levels = None;
                    let mut other_pcm = None;
                    let mut pcm = if let Some(speaker) = second.as_mut() {
                        let Some((mut mic, speaker)) =
                            paired_frame(&mut source, speaker, &mut raw_buf)
                        else {
                            std::thread::sleep(Duration::from_millis(4));
                            continue;
                        };
                        levels = Some([
                            crate::vad::compute_rms_db(&mic),
                            crate::vad::compute_rms_db(&speaker),
                        ]);
                        if split {
                            other_pcm = Some(speaker);
                        } else {
                            mix(&mut mic, &speaker);
                        }
                        mic
                    } else {
                        let n = source.consumer.slots().min(8192);
                        if n == 0 {
                            std::thread::sleep(Duration::from_millis(8));
                            continue;
                        }
                        source.read(n, &mut raw_buf)
                    };
                    let streaming = *streaming_cfg_w.lock();
                    let mut metrics = *metrics_w.lock();
                    let gaps = source.health.take_gaps().saturating_add(
                        second.as_ref().map_or(0, |input| input.health.take_gaps()),
                    );
                    metrics.discontinuities = metrics.discontinuities.saturating_add(gaps);
                    gaps_since_warning = gaps_since_warning.saturating_add(gaps);
                    if gaps_since_warning > 0
                        && last_warning.is_none_or(|time: std::time::Instant| {
                            time.elapsed() >= Duration::from_secs(5)
                        })
                    {
                        tracing::warn!(
                            ?mode,
                            gaps = gaps_since_warning,
                            "Audio input interrupted, continuing capture"
                        );
                        last_warning = Some(std::time::Instant::now());
                        gaps_since_warning = 0;
                    }
                    metrics.input_db = levels;
                    metrics.is_paused = paused;
                    primary.process(&mut pcm, streaming, &mut metrics);
                    if let (Some(other), Some(mut samples)) = (&mut secondary, other_pcm) {
                        let mut second_metrics = metrics;
                        other.process(&mut samples, streaming, &mut second_metrics);
                        metrics.is_speech |= second_metrics.is_speech;
                        metrics.speech_probability = metrics
                            .speech_probability
                            .max(second_metrics.speech_probability);
                        metrics.rms_db = metrics.rms_db.max(second_metrics.rms_db);
                        metrics.peak_hold_db =
                            metrics.peak_hold_db.max(second_metrics.peak_hold_db);
                    }
                    *metrics_w.lock() = metrics;
                }
                primary.flush();
                if let Some(other) = &mut secondary {
                    other.flush();
                }
            })
            .map_err(|e| CaptureError::BuildStream(e.to_string()))?;

        Ok((
            Self {
                _streams: streams,
                running,
                paused,
                monitor_only,
                live_cfg,
                streaming_cfg,
                worker: Some(worker),
                metrics,
                device_name,
                flush_requested,
            },
            segment_rx,
        ))
    }

    pub fn flush_remaining(&self) {
        self.flush_requested.store(true, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
        self.metrics.lock().is_paused = paused;
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn is_monitor_only(&self) -> bool {
        self.monitor_only
    }

    pub fn update_preprocessing(
        &self,
        preprocess_cfg: VoicePreprocessingConfig,
        vad_cfg: VadConfig,
    ) {
        *self.live_cfg.lock() = Some((preprocess_cfg, vad_cfg));
    }

    pub fn update_streaming(&self, enabled: bool, interval_ms: u32) {
        *self.streaming_cfg.lock() = (enabled, st_core::config::stream_interval_ms(interval_ms));
    }
}

impl Drop for AudioCaptureHandle {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

// A split session advances two independent preprocessors and segmenters with
// exactly the same number of samples, including silence on a suspended endpoint.
struct Channel {
    pp: VoicePreprocessor,
    vad: SpeechSegmenter,
    gate: f32,
    speech: bool,
    probability: f32,
    input_source: Option<AudioCaptureMode>,
    tx: mpsc::UnboundedSender<CapturedSegment>,
}

impl Channel {
    fn new(
        pp: VoicePreprocessingConfig,
        vad: VadConfig,
        input_source: Option<AudioCaptureMode>,
        tx: mpsc::UnboundedSender<CapturedSegment>,
    ) -> Self {
        Self {
            pp: VoicePreprocessor::new(pp, TARGET_SAMPLE_RATE),
            gate: vad.energy_gate_db,
            vad: SpeechSegmenter::new(vad),
            speech: false,
            probability: 0.,
            input_source,
            tx,
        }
    }

    fn update(&mut self, pp: VoicePreprocessingConfig, vad: VadConfig) {
        self.pp.update_config(pp);
        self.gate = vad.energy_gate_db;
        self.vad.update_config(vad);
    }

    fn emit(&self, (start_ms, end_ms, pcm_16khz): (u64, u64, Vec<f32>), is_partial: bool) {
        let _ = self.tx.send(CapturedSegment {
            input_source: self.input_source,
            start_ms,
            end_ms,
            pcm_16khz,
            is_partial,
        });
    }

    fn flush(&mut self) {
        if let Some(chunk) = self.vad.flush() {
            self.emit(chunk, false);
        }
        self.speech = false;
        self.probability = 0.;
    }

    fn process(
        &mut self,
        pcm: &mut [f32],
        (stream, interval): (bool, u32),
        m: &mut AudioCaptureMetrics,
    ) {
        let pp = self.pp.process_in_place(pcm);
        m.raw_rms_db = pp.raw_rms_db;
        m.rms_db = pp.processed_rms_db;
        m.peak_db = pp.peak_db;
        m.peak_hold_db = pp.peak_hold_db;
        m.noise_floor_db = pp.noise_floor_db;
        m.gain_applied_db = pp.gain_applied_db;
        if m.is_paused || m.is_monitoring {
            m.is_speech = !m.is_paused && m.rms_db >= self.gate;
            m.speech_probability = if m.is_speech { 0.85 } else { 0.05 };
            return;
        }
        let (result, emitted) = self.vad.push_samples(pcm);
        if let Some(v) = result {
            self.speech = v.is_speech;
            self.probability = v.speech_probability;
        }
        m.is_speech = self.speech;
        m.speech_probability = self.probability;
        if emitted.is_empty()
            && stream
            && let Some(chunk) = self
                .vad
                .take_partial_snapshot(interval.min(420), interval, 6)
        {
            self.emit(chunk, true);
        }
        for chunk in emitted {
            self.emit(chunk, false);
        }
    }
}

// WASAPI may flag a discontinuity on the first loopback packet, before
// there are any samples to lose. Keep real gaps observable off the callback.
#[derive(Default)]
struct StreamHealth {
    received_audio: AtomicBool,
    gaps: AtomicU32,
}

impl StreamHealth {
    fn discontinuity(&self) {
        if self.received_audio.load(Ordering::Relaxed) {
            self.gaps.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn take_gaps(&self) -> u32 {
        self.gaps.swap(0, Ordering::Relaxed)
    }
}

struct Source {
    health: Arc<StreamHealth>,
    rate: u32,
    consumer: rtrb::Consumer<f32>,
}

impl Source {
    fn read(&mut self, n: usize, scratch: &mut Vec<f32>) -> Vec<f32> {
        scratch.clear();
        if let Ok(chunk) = self.consumer.read_chunk(n) {
            let (a, b) = chunk.as_slices();
            scratch.extend_from_slice(a);
            scratch.extend_from_slice(b);
            chunk.commit_all();
        }
        linear_resample(scratch, self.rate, TARGET_SAMPLE_RATE)
    }

    fn frame_len(&self) -> usize {
        (self.rate as usize / 100).max(1)
    }
}

// Allow callback jitter, but keep the clock running when a loopback device
// suspends callbacks during silence. Resample before mixing so two hardware
// clocks advance by the same 10 ms interval.
fn paired_frame(
    mic: &mut Source,
    speaker: &mut Source,
    scratch: &mut Vec<f32>,
) -> Option<(Vec<f32>, Vec<f32>)> {
    let (m, s) = (mic.frame_len(), speaker.frame_len());
    let (a, b) = (mic.consumer.slots(), speaker.consumer.slots());
    if (a < m || b < s) && a < 5 * m && b < 5 * s {
        return None;
    }
    let mut pcm = mic.read(m.min(a), scratch);
    let mut other = speaker.read(s.min(b), scratch);
    pcm.resize(TARGET_SAMPLE_RATE as usize / 100, 0.);
    other.resize(pcm.len(), 0.);
    Some((pcm, other))
}

fn mix(pcm: &mut [f32], other: &[f32]) {
    for (i, v) in pcm.iter_mut().enumerate() {
        *v = ((*v + other.get(i).copied().unwrap_or_default()) * std::f32::consts::FRAC_1_SQRT_2)
            .clamp(-1., 1.);
    }
}

fn open_source(
    mode: AudioCaptureMode,
    preferred_device_name: Option<&str>,
) -> Result<(Stream, Source, String, u16), CaptureError> {
    let host = cpal::default_host();
    let (device, supported_config) = select_device_and_config(&host, mode, preferred_device_name)?;
    let device_name = device.to_string();

    let sample_format = supported_config.sample_format();
    let stream_config: StreamConfig = supported_config.into();
    // In WASAPI shared mode this increases queue capacity without changing
    // the device callback period. Leave headroom for startup scheduling jitter.
    #[cfg(target_os = "windows")]
    let stream_config = StreamConfig {
        buffer_size: cpal::BufferSize::Fixed((stream_config.sample_rate / 12).max(1)),
        ..stream_config
    };
    let in_sr = stream_config.sample_rate;
    let in_ch = (stream_config.channels as usize).max(1);

    let channels = stream_config.channels;
    // Lock-free SPSC ring buffer holding ~4 seconds of mono samples at device sample rate.
    let capacity = (in_sr as usize * 4).max(16_384);
    let (mut producer, consumer) = RingBuffer::<f32>::new(capacity);

    let inv_ch = 1.0 / in_ch as f32;
    let health = Arc::new(StreamHealth::default());
    let error_health = health.clone();
    let packet_health = health.clone();
    let err_fn = move |err: cpal::Error| {
        if err.kind() == cpal::ErrorKind::Xrun {
            error_health.discontinuity();
        } else {
            tracing::error!(?mode, "Audio capture stream error: {err}");
        }
    };

    // Zero-allocation, lock-free real-time audio callbacks!
    let stream = match sample_format {
        SampleFormat::F32 => device
            .build_input_stream(
                stream_config,
                move |data: &[f32], _| {
                    if !data.is_empty() {
                        packet_health.received_audio.store(true, Ordering::Relaxed);
                    }
                    for frame in data.chunks_exact(in_ch) {
                        let mut sum = 0.0f32;
                        for &s in frame {
                            sum += s;
                        }
                        let _ = producer.push(sum * inv_ch);
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| CaptureError::BuildStream(e.to_string()))?,
        SampleFormat::I16 => device
            .build_input_stream(
                stream_config,
                move |data: &[i16], _| {
                    let scale = inv_ch / i16::MAX as f32;
                    if !data.is_empty() {
                        packet_health.received_audio.store(true, Ordering::Relaxed);
                    }
                    for frame in data.chunks_exact(in_ch) {
                        let mut sum = 0.0f32;
                        for &s in frame {
                            sum += s as f32;
                        }
                        let _ = producer.push(sum * scale);
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| CaptureError::BuildStream(e.to_string()))?,
        SampleFormat::U16 => device
            .build_input_stream(
                stream_config,
                move |data: &[u16], _| {
                    let scale = inv_ch / 32768.0;
                    if !data.is_empty() {
                        packet_health.received_audio.store(true, Ordering::Relaxed);
                    }
                    for frame in data.chunks_exact(in_ch) {
                        let mut sum = 0.0f32;
                        for &s in frame {
                            sum += s as f32 - 32768.0;
                        }
                        let _ = producer.push(sum * scale);
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| CaptureError::BuildStream(e.to_string()))?,
        other => {
            return Err(CaptureError::StreamConfig(format!(
                "Unsupported sample format {other:?}"
            )));
        }
    };

    Ok((
        stream,
        Source {
            health,
            rate: in_sr,
            consumer,
        },
        device_name,
        channels,
    ))
}

fn select_device_and_config(
    host: &cpal::Host,
    mode: AudioCaptureMode,
    preferred: Option<&str>,
) -> Result<(cpal::Device, cpal::SupportedStreamConfig), CaptureError> {
    let clean_pref = preferred.map(|s| {
        s.strip_prefix("Microphone:")
            .or_else(|| s.strip_prefix("SystemLoopback:"))
            .unwrap_or(s)
            .trim_end_matches(" (WASAPI Loopback)")
    });

    match mode {
        AudioCaptureMode::Both => Err(CaptureError::NoDevice(mode)),
        AudioCaptureMode::Microphone => {
            let dev = match clean_pref {
                Some(name) => host
                    .input_devices()
                    .ok()
                    .and_then(|mut ds| ds.find(|d| d.to_string() == name)),
                None => host
                    .default_input_device()
                    .filter(|d| !crate::devices::is_monitor(&d.to_string()))
                    .or_else(|| {
                        host.input_devices()
                            .ok()?
                            .find(|d| !crate::devices::is_monitor(&d.to_string()))
                    }),
            }
            .ok_or(CaptureError::NoDevice(mode))?;
            let cfg = dev
                .default_input_config()
                .map_err(|e| CaptureError::StreamConfig(e.to_string()))?;
            Ok((dev, cfg))
        }
        AudioCaptureMode::SystemLoopback => {
            #[cfg(target_os = "windows")]
            {
                if let Some(name) = clean_pref
                    && !preferred.is_some_and(|n| n.ends_with(" (WASAPI Loopback)"))
                    && crate::devices::is_monitor(name)
                    && let Some(dev) = host
                        .input_devices()
                        .ok()
                        .and_then(|mut ds| ds.find(|d| d.to_string() == name))
                {
                    let cfg = dev
                        .default_input_config()
                        .map_err(|e| CaptureError::StreamConfig(e.to_string()))?;
                    return Ok((dev, cfg));
                }
                let dev = match clean_pref {
                    Some(name) => host
                        .output_devices()
                        .ok()
                        .and_then(|mut ds| ds.find(|d| d.to_string() == name)),
                    None => host.default_output_device(),
                }
                .ok_or(CaptureError::NoDevice(mode))?;
                let cfg = dev
                    .default_output_config()
                    .map_err(|e| CaptureError::StreamConfig(e.to_string()))?;
                Ok((dev, cfg))
            }
            #[cfg(not(target_os = "windows"))]
            {
                let dev = host
                    .input_devices()
                    .ok()
                    .and_then(|mut inputs| {
                        inputs.find(|d| {
                            let name = d.to_string();
                            clean_pref.is_none_or(|p| p == name)
                                && crate::devices::is_monitor(&name)
                        })
                    })
                    .ok_or(CaptureError::NoDevice(mode))?;
                let cfg = dev
                    .default_input_config()
                    .map_err(|e| CaptureError::StreamConfig(e.to_string()))?;
                Ok((dev, cfg))
            }
        }
    }
}

pub fn linear_resample(samples: &[f32], in_sr: u32, out_sr: u32) -> Vec<f32> {
    if samples.is_empty() || in_sr == out_sr || in_sr == 0 {
        return samples.to_vec();
    }
    let ratio = in_sr as f64 / out_sr as f64;
    let out_len = ((samples.len() as f64) / ratio).round() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let a = samples.get(idx).copied().unwrap_or(0.0);
        let b = samples.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

#[cfg(test)]
mod mixer_tests {
    use super::*;
    fn source(rate: u32, n: usize, value: f32) -> Source {
        let (mut tx, consumer) = RingBuffer::new(4096);
        for _ in 0..n {
            tx.push(value).unwrap();
        }
        Source {
            rate,
            consumer,
            health: Arc::default(),
        }
    }

    #[test]
    fn split_channels_preserve_overlapping_speech_and_silence() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let new_channel = |mode| {
            Channel::new(
                VoicePreprocessingConfig {
                    enabled: false,
                    ..Default::default()
                },
                VadConfig::default(),
                Some(mode),
                tx.clone(),
            )
        };
        let mut mic = new_channel(AudioCaptureMode::Microphone);
        let mut speaker = new_channel(AudioCaptureMode::SystemLoopback);
        for i in 0..300 {
            let mut a = [if i < 90 { 0.25 } else { 0. }; 160];
            let mut b = [if (50..160).contains(&i) { -0.5 } else { 0. }; 160];
            mic.process(&mut a, (false, 850), &mut AudioCaptureMetrics::default());
            speaker.process(&mut b, (false, 850), &mut AudioCaptureMetrics::default());
        }
        mic.flush();
        speaker.flush();
        let a = rx.try_recv().unwrap();
        let b = rx.try_recv().unwrap();
        assert_eq!(a.input_source, Some(AudioCaptureMode::Microphone));
        assert_eq!(b.input_source, Some(AudioCaptureMode::SystemLoopback));
        assert!(a.start_ms < b.start_ms && b.start_ms < a.end_ms);
        assert!(a.pcm_16khz.iter().all(|v| *v >= 0.));
        assert!(b.pcm_16khz.iter().all(|v| *v <= 0.));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn initial_discontinuity_is_not_dropped_audio() {
        let health = StreamHealth::default();
        health.discontinuity();
        assert_eq!(health.take_gaps(), 0);
        health.received_audio.store(true, Ordering::Relaxed);
        health.discontinuity();
        health.discontinuity();
        assert_eq!(health.take_gaps(), 2);
        assert_eq!(health.take_gaps(), 0);
    }

    #[test]
    fn different_rates_share_a_clock_and_limit_peaks() {
        let mut mic = source(44100, 882, 0.75);
        let mut spk = source(48000, 960, 0.75);
        for _ in 0..2 {
            let (mut pcm, other) = paired_frame(&mut mic, &mut spk, &mut vec![]).unwrap();
            mix(&mut pcm, &other);
            assert_eq!(pcm.len(), 160);
            assert!(pcm.iter().all(|v| *v == 1.0));
        }
        assert_eq!((mic.consumer.slots(), spk.consumer.slots()), (0, 0));
    }

    #[test]
    fn silent_loopback_does_not_stall_or_duplicate_mic() {
        let mut mic = source(48000, 2400, 0.5);
        let mut spk = source(44100, 0, 0.);
        let (mut pcm, other) = paired_frame(&mut mic, &mut spk, &mut vec![]).unwrap();
        mix(&mut pcm, &other);
        assert!(pcm.iter().all(|v| (0.35..0.36).contains(v)));
        assert!(paired_frame(&mut mic, &mut spk, &mut vec![]).is_none());
    }
}

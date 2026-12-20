use crate::preprocess::VoicePreprocessor;
use crate::vad::{SpeechSegmenter, TARGET_SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use rtrb::RingBuffer;
use st_core::{AudioCaptureMode, VadConfig, VoicePreprocessingConfig};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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
        streaming_enabled: bool,
        streaming_interval_ms: u32,
    ) -> Result<(Self, mpsc::UnboundedReceiver<CapturedSegment>), CaptureError> {
        Self::start_inner(
            mode,
            preferred_device_name,
            loopback,
            vad_cfg,
            preprocess_cfg,
            Some((streaming_enabled, streaming_interval_ms)),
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
            streaming_interval_ms.clamp(400, 2500),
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
                let mut preprocessor = VoicePreprocessor::new(preprocess_cfg, TARGET_SAMPLE_RATE);
                let mut cur_gate_db = vad_cfg.energy_gate_db;
                let mut segmenter = SpeechSegmenter::new(vad_cfg);
                let mut raw_buf = Vec::with_capacity(4096);
                let mut was_paused = false;
                while running_w.load(Ordering::Relaxed) {
                    if let Some((next_pp, next_vad)) = live_cfg_w.lock().take() {
                        cur_gate_db = next_vad.energy_gate_db;
                        preprocessor.update_config(next_pp);
                        segmenter.update_config(next_vad);
                    }
                    let is_paused = paused_w.load(Ordering::Relaxed);
                    if is_paused && !was_paused {
                        if !monitor_only {
                            if let Some((start_ms, end_ms, pcm_16khz)) = segmenter.flush() {
                                let _ = segment_tx.send(CapturedSegment {
                                    start_ms,
                                    end_ms,
                                    pcm_16khz,
                                    is_partial: false,
                                });
                            }
                        }
                    }
                    was_paused = is_paused;

                    let pcm = if let Some(speaker) = second.as_mut() {
                        mixed_frame(&mut source, speaker, &mut raw_buf)
                    } else {
                        let n = source.consumer.slots().min(8192);
                        (n > 0).then(|| source.read(n, &mut raw_buf))
                    };
                    if let Some(mut pcm_16k) = pcm {
                        let pp = preprocessor.process_in_place(&mut pcm_16k);
                        if !is_paused && !monitor_only {
                            let (vad_res, emitted) = segmenter.push_samples(&pcm_16k);
                            let mut m = metrics_w.lock();
                            m.raw_rms_db = pp.raw_rms_db;
                            m.rms_db = pp.processed_rms_db;
                            m.peak_db = pp.peak_db;
                            m.peak_hold_db = pp.peak_hold_db;
                            m.noise_floor_db = pp.noise_floor_db;
                            m.gain_applied_db = pp.gain_applied_db;
                            m.is_paused = false;
                            m.is_monitoring = false;
                            if let Some(v) = vad_res {
                                m.speech_probability = v.speech_probability;
                                m.is_speech = v.is_speech;
                            }
                            drop(m);
                            for (start_ms, end_ms, pcm_16khz) in &emitted {
                                let _ = segment_tx.send(CapturedSegment {
                                    start_ms: *start_ms,
                                    end_ms: *end_ms,
                                    pcm_16khz: pcm_16khz.clone(),
                                    is_partial: false,
                                });
                            }
                            if emitted.is_empty() {
                                let (stream_on, stream_ms) = *streaming_cfg_w.lock();
                                if stream_on {
                                    if let Some((start_ms, end_ms, pcm_16khz)) =
                                        segmenter.take_partial_snapshot(420, stream_ms, 6)
                                    {
                                        let _ = segment_tx.send(CapturedSegment {
                                            start_ms,
                                            end_ms,
                                            pcm_16khz,
                                            is_partial: true,
                                        });
                                    }
                                }
                            }
                        } else {
                            let (vad_res, _) = segmenter.push_samples(&[]);
                            let _ = vad_res;
                            let mut m = metrics_w.lock();
                            m.raw_rms_db = pp.raw_rms_db;
                            m.rms_db = pp.processed_rms_db;
                            m.peak_db = pp.peak_db;
                            m.peak_hold_db = pp.peak_hold_db;
                            m.noise_floor_db = pp.noise_floor_db;
                            m.gain_applied_db = pp.gain_applied_db;
                            m.is_paused = is_paused;
                            m.is_monitoring = monitor_only;
                            m.is_speech = !is_paused && pp.processed_rms_db >= cur_gate_db;
                            m.speech_probability = if m.is_speech { 0.85 } else { 0.05 };
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(8));
                    }

                    if !monitor_only && flush_w.swap(false, Ordering::Relaxed) {
                        if let Some((start_ms, end_ms, pcm_16khz)) = segmenter.flush() {
                            let _ = segment_tx.send(CapturedSegment {
                                start_ms,
                                end_ms,
                                pcm_16khz,
                                is_partial: false,
                            });
                        }
                    }
                }
                if !monitor_only {
                    if let Some((start_ms, end_ms, pcm_16khz)) = segmenter.flush() {
                        let _ = segment_tx.send(CapturedSegment {
                            start_ms,
                            end_ms,
                            pcm_16khz,
                            is_partial: false,
                        });
                    }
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
        *self.streaming_cfg.lock() = (enabled, interval_ms.clamp(400, 2500));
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

struct Source {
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
// clocks feed one VAD, one set of timestamps and one recognition queue.
fn mixed_frame(mic: &mut Source, speaker: &mut Source, scratch: &mut Vec<f32>) -> Option<Vec<f32>> {
    let (m, s) = (mic.frame_len(), speaker.frame_len());
    let (a, b) = (mic.consumer.slots(), speaker.consumer.slots());
    if (a < m || b < s) && a < 5 * m && b < 5 * s {
        return None;
    }
    let mut pcm = mic.read(m.min(a), scratch);
    let other = speaker.read(s.min(b), scratch);
    pcm.resize(TARGET_SAMPLE_RATE as usize / 100, 0.);
    for (i, v) in pcm.iter_mut().enumerate() {
        *v = ((*v + other.get(i).copied().unwrap_or_default()) * std::f32::consts::FRAC_1_SQRT_2)
            .clamp(-1., 1.);
    }
    Some(pcm)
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
    let in_sr = stream_config.sample_rate;
    let in_ch = (stream_config.channels as usize).max(1);

    let channels = stream_config.channels;
    // Lock-free SPSC ring buffer holding ~4 seconds of mono samples at device sample rate.
    let capacity = (in_sr as usize * 4).max(16_384);
    let (mut producer, consumer) = RingBuffer::<f32>::new(capacity);

    let inv_ch = 1.0 / in_ch as f32;
    let err_fn = |err| tracing::error!("Audio capture stream error: {err}");

    // Zero-allocation, lock-free real-time audio callbacks!
    let stream = match sample_format {
        SampleFormat::F32 => device
            .build_input_stream(
                stream_config,
                move |data: &[f32], _| {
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
        Source { rate, consumer }
    }

    #[test]
    fn different_rates_share_a_clock_and_limit_peaks() {
        let mut mic = source(44100, 882, 0.75);
        let mut spk = source(48000, 960, 0.75);
        for _ in 0..2 {
            let pcm = mixed_frame(&mut mic, &mut spk, &mut vec![]).unwrap();
            assert_eq!(pcm.len(), 160);
            assert!(pcm.iter().all(|v| *v == 1.0));
        }
        assert_eq!((mic.consumer.slots(), spk.consumer.slots()), (0, 0));
    }

    #[test]
    fn silent_loopback_does_not_stall_or_duplicate_mic() {
        let mut mic = source(48000, 2400, 0.5);
        let mut spk = source(44100, 0, 0.);
        let pcm = mixed_frame(&mut mic, &mut spk, &mut vec![]).unwrap();
        assert!(pcm.iter().all(|v| (0.35..0.36).contains(v)));
        assert!(mixed_frame(&mut mic, &mut spk, &mut vec![]).is_none());
    }
}

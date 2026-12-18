use crate::vad::{SpeechSegmenter, TARGET_SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use rtrb::RingBuffer;
use st_core::{AudioCaptureMode, VadConfig};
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

#[derive(Debug, Clone, Copy, Default)]
pub struct AudioCaptureMetrics {
    pub rms_db: f32,
    pub speech_probability: f32,
    pub is_speech: bool,
    pub device_sample_rate: u32,
    pub device_channels: u16,
}

#[derive(Debug, Clone)]
pub struct CapturedSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub pcm_16khz: Vec<f32>,
}

/// Active live audio capture stream (Mic or System Loopback).
/// Best-practice real-time architecture: the `cpal` audio callback performs ZERO heap
/// allocations and ZERO mutex locks, pushing mono samples into a lock-free `rtrb` ring
/// buffer drained by a dedicated worker thread.
pub struct AudioCaptureHandle {
    _stream: Stream,
    running: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    pub metrics: Arc<Mutex<AudioCaptureMetrics>>,
    pub device_name: String,
    flush_requested: Arc<AtomicBool>,
}

impl AudioCaptureHandle {
    pub fn start(
        mode: AudioCaptureMode,
        preferred_device_name: Option<&str>,
        vad_cfg: VadConfig,
    ) -> Result<(Self, mpsc::UnboundedReceiver<CapturedSegment>), CaptureError> {
        let host = cpal::default_host();
        let (device, supported_config) = select_device_and_config(&host, mode, preferred_device_name)?;
        let device_name = device.to_string();

        let sample_format = supported_config.sample_format();
        let stream_config: StreamConfig = supported_config.into();
        let in_sr = stream_config.sample_rate;
        let in_ch = (stream_config.channels as usize).max(1);

        let metrics = Arc::new(Mutex::new(AudioCaptureMetrics {
            rms_db: -90.0,
            speech_probability: 0.0,
            is_speech: false,
            device_sample_rate: in_sr,
            device_channels: stream_config.channels,
        }));

        // Lock-free SPSC ring buffer holding ~4 seconds of mono samples at device sample rate.
        let capacity = (in_sr as usize * 4).max(16_384);
        let (mut producer, mut consumer) = RingBuffer::<f32>::new(capacity);

        let (segment_tx, segment_rx) = mpsc::unbounded_channel();
        let running = Arc::new(AtomicBool::new(true));
        let flush_requested = Arc::new(AtomicBool::new(false));

        let running_w = Arc::clone(&running);
        let flush_w = Arc::clone(&flush_requested);
        let metrics_w = Arc::clone(&metrics);
        let worker = std::thread::Builder::new()
            .name("st-audio-vad-worker".into())
            .spawn(move || {
                let mut segmenter = SpeechSegmenter::new(vad_cfg);
                let mut raw_buf = Vec::with_capacity(4096);
                while running_w.load(Ordering::Relaxed) {
                    let available = consumer.slots();
                    if available > 0 {
                        raw_buf.clear();
                        let take = available.min(8192);
                        if let Ok(chunk) = consumer.read_chunk(take) {
                            let (s1, s2) = chunk.as_slices();
                            raw_buf.extend_from_slice(s1);
                            raw_buf.extend_from_slice(s2);
                            chunk.commit_all();
                        }
                        let pcm_16k = linear_resample(&raw_buf, in_sr, TARGET_SAMPLE_RATE);
                        let (vad_res, emitted) = segmenter.push_samples(&pcm_16k);
                        if let Some(v) = vad_res {
                            let mut m = metrics_w.lock();
                            m.rms_db = v.rms_db;
                            m.speech_probability = v.speech_probability;
                            m.is_speech = v.is_speech;
                        }
                        for (start_ms, end_ms, pcm_16khz) in emitted {
                            let _ = segment_tx.send(CapturedSegment {
                                start_ms,
                                end_ms,
                                pcm_16khz,
                            });
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(8));
                    }

                    if flush_w.swap(false, Ordering::Relaxed) {
                        if let Some((start_ms, end_ms, pcm_16khz)) = segmenter.flush() {
                            let _ = segment_tx.send(CapturedSegment {
                                start_ms,
                                end_ms,
                                pcm_16khz,
                            });
                        }
                    }
                }
                if let Some((start_ms, end_ms, pcm_16khz)) = segmenter.flush() {
                    let _ = segment_tx.send(CapturedSegment {
                        start_ms,
                        end_ms,
                        pcm_16khz,
                    });
                }
            })
            .map_err(|e| CaptureError::BuildStream(e.to_string()))?;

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
                running.store(false, Ordering::Relaxed);
                let _ = worker.join();
                return Err(CaptureError::StreamConfig(format!(
                    "Unsupported sample format {other:?}"
                )));
            }
        };

        stream
            .play()
            .map_err(|e| CaptureError::PlayStream(e.to_string()))?;

        Ok((
            Self {
                _stream: stream,
                running,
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
}

impl Drop for AudioCaptureHandle {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

fn select_device_and_config(
    host: &cpal::Host,
    mode: AudioCaptureMode,
    preferred: Option<&str>,
) -> Result<(cpal::Device, cpal::SupportedStreamConfig), CaptureError> {
    let clean_pref = preferred.map(|s| s.trim_end_matches(" (WASAPI Loopback)"));

    match mode {
        AudioCaptureMode::Microphone => {
            let dev = clean_pref
                .and_then(|name| host.input_devices().ok()?.find(|d| d.to_string() == name))
                .or_else(|| host.default_input_device())
                .ok_or(CaptureError::NoDevice(mode))?;
            let cfg = dev
                .default_input_config()
                .map_err(|e| CaptureError::StreamConfig(e.to_string()))?;
            Ok((dev, cfg))
        }
        AudioCaptureMode::SystemLoopback => {
            #[cfg(target_os = "windows")]
            {
                let dev = clean_pref
                    .and_then(|name| host.output_devices().ok()?.find(|d| d.to_string() == name))
                    .or_else(|| host.default_output_device())
                    .ok_or(CaptureError::NoDevice(mode))?;
                let cfg = dev
                    .default_output_config()
                    .map_err(|e| CaptureError::StreamConfig(e.to_string()))?;
                Ok((dev, cfg))
            }
            #[cfg(not(target_os = "windows"))]
            {
                let dev = clean_pref
                    .and_then(|name| host.input_devices().ok()?.find(|d| d.to_string() == name))
                    .or_else(|| {
                        host.input_devices().ok()?.find(|d| {
                            let l = d.to_string().to_lowercase();
                            l.contains("monitor")
                                || l.contains("loopback")
                                || l.contains("blackhole")
                        })
                    })
                    .or_else(|| host.default_input_device())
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

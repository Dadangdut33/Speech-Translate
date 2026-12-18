use crate::vad::{SpeechSegmenter, TARGET_SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use st_core::{AudioCaptureMode, VadConfig};
use std::sync::Arc;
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

/// Active live audio capture stream (Mic or System Loopback). Dropping stops capture cleanly.
pub struct AudioCaptureHandle {
    _stream: Stream,
    pub metrics: Arc<Mutex<AudioCaptureMetrics>>,
    pub device_name: String,
    segmenter: Arc<Mutex<SpeechSegmenter>>,
    segment_tx: mpsc::UnboundedSender<CapturedSegment>,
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
        let in_ch = stream_config.channels as usize;

        let metrics = Arc::new(Mutex::new(AudioCaptureMetrics {
            rms_db: -90.0,
            speech_probability: 0.0,
            is_speech: false,
            device_sample_rate: in_sr,
            device_channels: stream_config.channels,
        }));
        let segmenter = Arc::new(Mutex::new(SpeechSegmenter::new(vad_cfg)));
        let (segment_tx, segment_rx) = mpsc::unbounded_channel();

        let metrics_cb = Arc::clone(&metrics);
        let seg_cb = Arc::clone(&segmenter);
        let tx_cb = segment_tx.clone();
        let err_fn = |err| tracing::error!("Audio capture stream error: {err}");

        let process_mono = move |mono: Vec<f32>| {
            let pcm_16k = linear_resample(&mono, in_sr, TARGET_SAMPLE_RATE);
            let mut guard = seg_cb.lock();
            let (vad_res, emitted) = guard.push_samples(&pcm_16k);
            if let Some(v) = vad_res {
                let mut m = metrics_cb.lock();
                m.rms_db = v.rms_db;
                m.speech_probability = v.speech_probability;
                m.is_speech = v.is_speech;
            }
            for (start_ms, end_ms, pcm_16khz) in emitted {
                let _ = tx_cb.send(CapturedSegment {
                    start_ms,
                    end_ms,
                    pcm_16khz,
                });
            }
        };

        let stream = match sample_format {
            SampleFormat::F32 => {
                let cb = process_mono;
                device
                    .build_input_stream(
                        stream_config,
                        move |data: &[f32], _| cb(downmix_f32(data, in_ch)),
                        err_fn,
                        None,
                    )
                    .map_err(|e| CaptureError::BuildStream(e.to_string()))?
            }
            SampleFormat::I16 => {
                let cb = process_mono;
                device
                    .build_input_stream(
                        stream_config,
                        move |data: &[i16], _| {
                            let f: Vec<f32> = data.iter().map(|&s| s as f32 / i16::MAX as f32).collect();
                            cb(downmix_f32(&f, in_ch));
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| CaptureError::BuildStream(e.to_string()))?
            }
            SampleFormat::U16 => {
                let cb = process_mono;
                device
                    .build_input_stream(
                        stream_config,
                        move |data: &[u16], _| {
                            let f: Vec<f32> = data
                                .iter()
                                .map(|&s| (s as f32 - 32768.0) / 32768.0)
                                .collect();
                            cb(downmix_f32(&f, in_ch));
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| CaptureError::BuildStream(e.to_string()))?
            }
            other => {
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
                metrics,
                device_name,
                segmenter,
                segment_tx,
            },
            segment_rx,
        ))
    }

    pub fn flush_remaining(&self) {
        if let Some((start_ms, end_ms, pcm_16khz)) = self.segmenter.lock().flush() {
            let _ = self.segment_tx.send(CapturedSegment {
                start_ms,
                end_ms,
                pcm_16khz,
            });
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
                .and_then(|name| {
                    host.input_devices()
                        .ok()?
                        .find(|d| d.to_string() == name)
                })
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
                    .and_then(|name| {
                        host.output_devices()
                            .ok()?
                            .find(|d| d.to_string() == name)
                    })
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
                    .and_then(|name| {
                        host.input_devices()
                            .ok()?
                            .find(|d| d.to_string() == name)
                    })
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

fn downmix_f32(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    let frames = interleaved.len() / channels;
    let mut mono = Vec::with_capacity(frames);
    let inv = 1.0 / channels as f32;
    for chunk in interleaved.chunks_exact(channels) {
        let sum: f32 = chunk.iter().sum();
        mono.push(sum * inv);
    }
    mono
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

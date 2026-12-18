use crate::capture::linear_resample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Lightweight audio playback engine used by both the Subtitle Editor and Speech-to-Speech TTS.
pub struct AudioPlayer {
    _stream: Option<Stream>,
    samples: Arc<Mutex<Vec<f32>>>,
    cursor: Arc<AtomicUsize>,
    playing: Arc<AtomicBool>,
    sample_rate: u32,
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioPlayer {
    pub fn new() -> Self {
        Self {
            _stream: None,
            samples: Arc::new(Mutex::new(Vec::new())),
            cursor: Arc::new(AtomicUsize::new(0)),
            playing: Arc::new(AtomicBool::new(false)),
            sample_rate: 48_000,
        }
    }

    pub fn load_pcm(&mut self, pcm: &[f32], pcm_sample_rate: u32, output_device: Option<&str>) -> Result<(), String> {
        let host = cpal::default_host();
        let dev = output_device
            .and_then(|name| {
                host.output_devices()
                    .ok()?
                    .find(|d| d.to_string() == name)
            })
            .or_else(|| host.default_output_device())
            .ok_or_else(|| "No audio output device available".to_string())?;

        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let out_sr = cfg.sample_rate();
        let channels = cfg.channels() as usize;
        let fmt = cfg.sample_format();
        let stream_cfg: StreamConfig = cfg.into();

        let resampled = linear_resample(pcm, pcm_sample_rate, out_sr);
        *self.samples.lock() = resampled;
        self.cursor.store(0, Ordering::Relaxed);
        self.sample_rate = out_sr;

        let samples_ref = Arc::clone(&self.samples);
        let cursor_ref = Arc::clone(&self.cursor);
        let playing_ref = Arc::clone(&self.playing);
        let err_fn = |err| tracing::error!("Playback error: {err}");

        let stream = match fmt {
            SampleFormat::F32 => dev
                .build_output_stream(
                    stream_cfg,
                    move |out: &mut [f32], _| {
                        if !playing_ref.load(Ordering::Relaxed) {
                            out.fill(0.0);
                            return;
                        }
                        let data = samples_ref.lock();
                        let mut pos = cursor_ref.load(Ordering::Relaxed);
                        for frame in out.chunks_exact_mut(channels) {
                            let val = data.get(pos).copied().unwrap_or(0.0);
                            if pos < data.len() {
                                pos += 1;
                            } else {
                                playing_ref.store(false, Ordering::Relaxed);
                            }
                            frame.fill(val);
                        }
                        cursor_ref.store(pos, Ordering::Relaxed);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())?,
            _ => {
                return Err(format!("Unsupported playback sample format: {fmt:?}"));
            }
        };

        stream.play().map_err(|e| e.to_string())?;
        self._stream = Some(stream);
        Ok(())
    }

    pub fn play(&self) {
        self.playing.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.playing.store(false, Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn seek_ms(&self, ms: u64) {
        let idx = ((ms as u128 * self.sample_rate as u128) / 1000) as usize;
        let len = self.samples.lock().len();
        self.cursor.store(idx.min(len), Ordering::Relaxed);
    }

    pub fn position_ms(&self) -> u64 {
        let pos = self.cursor.load(Ordering::Relaxed) as u128;
        ((pos * 1000) / self.sample_rate.max(1) as u128) as u64
    }
}

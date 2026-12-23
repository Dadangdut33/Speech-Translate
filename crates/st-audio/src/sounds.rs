use crate::capture::linear_resample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

pub struct BuiltinSound {
    pub id: &'static str,
    pub label: &'static str,
    pub wav_bytes: &'static [u8],
}

/// Built-in gentle feedback chimes sourced from Screen Translate.
pub const BUILTIN_SOUNDS: &[BuiltinSound] = &[
    BuiltinSound {
        id: "classic_beep",
        label: "Classic Beep",
        wav_bytes: include_bytes!("../../../assets/sounds/classic_beep.wav"),
    },
    BuiltinSound {
        id: "soft_chime",
        label: "Soft Chime",
        wav_bytes: include_bytes!("../../../assets/sounds/soft_chime.wav"),
    },
    BuiltinSound {
        id: "success_chord",
        label: "Success Chord",
        wav_bytes: include_bytes!("../../../assets/sounds/success_chord.wav"),
    },
    BuiltinSound {
        id: "subtle_tick",
        label: "Subtle Tick",
        wav_bytes: include_bytes!("../../../assets/sounds/subtle_tick.wav"),
    },
    BuiltinSound {
        id: "crystal_ping",
        label: "Crystal Ping",
        wav_bytes: include_bytes!("../../../assets/sounds/crystal_ping.wav"),
    },
    BuiltinSound {
        id: "crisp_pop",
        label: "Crisp Pop",
        wav_bytes: include_bytes!("../../../assets/sounds/crisp_pop.wav"),
    },
    BuiltinSound {
        id: "shutter_soft",
        label: "Shutter Soft",
        wav_bytes: include_bytes!("../../../assets/sounds/shutter_soft.wav"),
    },
    BuiltinSound {
        id: "gentle_error",
        label: "Gentle Error",
        wav_bytes: include_bytes!("../../../assets/sounds/gentle_error.wav"),
    },
];

pub fn sound_label(id: &str) -> String {
    BUILTIN_SOUNDS
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.label.to_string())
        .unwrap_or_else(|| id.to_string())
}

pub fn next_builtin_sound_id(current: &str) -> String {
    let idx = BUILTIN_SOUNDS
        .iter()
        .position(|s| s.id == current)
        .map(|i| (i + 1) % BUILTIN_SOUNDS.len())
        .unwrap_or(0);
    BUILTIN_SOUNDS[idx].id.to_string()
}

/// Plays a built-in sound ID or custom `.wav` file on a detached OS thread without blocking the UI.
pub fn play_sound_cue(sound_id: &str, custom_path: &str, volume: f32) {
    let vol = volume.clamp(0.0, 1.0);
    if vol <= 0.001 {
        return;
    }
    let bytes: Option<Vec<u8>> =
        if !custom_path.trim().is_empty() && Path::new(custom_path).exists() {
            std::fs::read(custom_path).ok()
        } else {
            BUILTIN_SOUNDS
                .iter()
                .find(|s| s.id == sound_id)
                .map(|s| s.wav_bytes.to_vec())
        };
    let Some(wav_data) = bytes else {
        return;
    };
    std::thread::spawn(move || {
        let _ = play_wav_bytes_blocking(&wav_data, vol);
    });
}

fn play_wav_bytes_blocking(wav_data: &[u8], volume: f32) -> Result<(), String> {
    let mut reader = hound::WavReader::new(Cursor::new(wav_data)).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    let mono: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let max_v = ((1i64 << (spec.bits_per_sample.saturating_sub(1))) - 1).max(1) as f32;
            let raw: Vec<f32> = reader
                .samples::<i32>()
                .filter_map(Result::ok)
                .map(|s| (s as f32 / max_v) * volume)
                .collect();
            collapse_to_mono(&raw, spec.channels as usize)
        }
        hound::SampleFormat::Float => {
            let raw: Vec<f32> = reader
                .samples::<f32>()
                .filter_map(Result::ok)
                .map(|s| s * volume)
                .collect();
            collapse_to_mono(&raw, spec.channels as usize)
        }
    };
    if mono.is_empty() {
        return Ok(());
    }

    let host = cpal::default_host();
    let dev = host
        .default_output_device()
        .ok_or_else(|| "No default audio output device".to_string())?;
    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
    let out_sr = cfg.sample_rate();
    let channels = cfg.channels() as usize;
    let fmt = cfg.sample_format();
    let stream_cfg: StreamConfig = cfg.into();

    let resampled = Arc::new(linear_resample(&mono, spec.sample_rate, out_sr));
    let total = resampled.len();
    let cursor = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let samples_ref = Arc::clone(&resampled);
    let cursor_ref = Arc::clone(&cursor);
    let done_ref = Arc::clone(&done);

    let stream = match fmt {
        SampleFormat::F32 => dev
            .build_output_stream(
                stream_cfg,
                move |out: &mut [f32], _| {
                    let mut pos = cursor_ref.load(Ordering::Relaxed);
                    for frame in out.chunks_exact_mut(channels) {
                        let val = samples_ref.get(pos).copied().unwrap_or(0.0);
                        if pos < total {
                            pos += 1;
                        } else {
                            done_ref.store(true, Ordering::Relaxed);
                        }
                        frame.fill(val);
                    }
                    cursor_ref.store(pos, Ordering::Relaxed);
                },
                |_| {},
                None,
            )
            .map_err(|e| e.to_string())?,
        _ => return Ok(()),
    };
    stream.play().map_err(|e| e.to_string())?;
    let max_wait =
        Duration::from_millis(((total as f32 / out_sr.max(1) as f32) * 1000.0) as u64 + 350);
    let start = std::time::Instant::now();
    while !done.load(Ordering::Relaxed) && start.elapsed() < max_wait {
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

fn collapse_to_mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks(channels)
        .map(|ch| ch.iter().sum::<f32>() / ch.len() as f32)
        .collect()
}

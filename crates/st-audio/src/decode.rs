use crate::capture::linear_resample;
use crate::vad::TARGET_SAMPLE_RATE;
use std::path::Path;
use std::process::Command;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("Failed to open file: {0}")]
    Io(#[from] std::io::Error),
    #[error("No decodable audio track found in {0}")]
    NoAudioTrack(String),
    #[error("Decoding failed (and ffmpeg fallback unavailable): {0}")]
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub pcm_16khz: Vec<f32>,
    pub sample_rate: u32,
    pub duration_ms: u64,
    pub peaks: Vec<f32>,
}

/// Decode audio/video files natively with `symphonia` (WAV, MP3, FLAC, OGG, AAC/M4A, ALAC),
/// seamlessly falling back to `ffmpeg` for `.opus` (#70) and exotic video containers (MKV/MP4/AVI/MOV/WMA).
pub fn decode_file_to_16khz_mono(path: &Path) -> Result<DecodedAudio, DecodeError> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    // `.opus` and video containers go cleanly through ffmpeg if available, else try symphonia first.
    let pcm_16khz = if ext == "opus" || matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "avi" | "mov" | "wma") {
        decode_via_ffmpeg(path).or_else(|_| decode_via_symphonia(path))?
    } else {
        decode_via_symphonia(path).or_else(|_| decode_via_ffmpeg(path))?
    };

    let duration_ms = (pcm_16khz.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64;
    let peaks = compute_waveform_peaks(&pcm_16khz, 400);
    Ok(DecodedAudio {
        pcm_16khz,
        sample_rate: TARGET_SAMPLE_RATE,
        duration_ms,
        peaks,
    })
}

fn decode_via_symphonia(path: &Path) -> Result<Vec<f32>, DecodeError> {
    let file = std::fs::File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| DecodeError::Failed(e.to_string()))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| DecodeError::NoAudioTrack(path.display().to_string()))?;
    let track_id = track.id;
    let in_sr = track.codec_params.sample_rate.unwrap_or(TARGET_SAMPLE_RATE);
    let channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(1);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| DecodeError::Failed(e.to_string()))?;

    let mut mono = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        if let Ok(decoded) = decoder.decode(&packet) {
            let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
            buf.copy_interleaved_ref(decoded);
            let samples = buf.samples();
            if channels <= 1 {
                mono.extend_from_slice(samples);
            } else {
                let inv = 1.0 / channels as f32;
                for frame in samples.chunks_exact(channels) {
                    mono.push(frame.iter().sum::<f32>() * inv);
                }
            }
        }
    }
    Ok(linear_resample(&mono, in_sr, TARGET_SAMPLE_RATE))
}

fn decode_via_ffmpeg(path: &Path) -> Result<Vec<f32>, DecodeError> {
    let mut cmd = Command::new("ffmpeg");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .args([
            "-v",
            "error",
            "-i",
            &path.to_string_lossy(),
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "f32le",
            "pipe:1",
        ])
        .output()
        .map_err(|e| DecodeError::Failed(format!("ffmpeg exec failed: {e}")))?;

    if !output.status.success() {
        return Err(DecodeError::Failed(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }

    let bytes = output.stdout;
    let mut pcm = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        pcm.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(pcm)
}

/// Compute normalized peak amplitudes (`0.0..=1.0`) for the Subtitle Editor waveform canvas.
pub fn compute_waveform_peaks(samples: &[f32], num_bins: usize) -> Vec<f32> {
    if samples.is_empty() || num_bins == 0 {
        return vec![0.0; num_bins];
    }
    let bin_size = (samples.len() / num_bins).max(1);
    let mut peaks = Vec::with_capacity(num_bins);
    for i in 0..num_bins {
        let start = i * bin_size;
        if start >= samples.len() {
            peaks.push(0.0);
            continue;
        }
        let end = ((i + 1) * bin_size).min(samples.len());
        let peak = samples[start..end]
            .iter()
            .fold(0.0f32, |acc, &s| acc.max(s.abs()));
        peaks.push(peak.clamp(0.0, 1.0));
    }
    peaks
}

use crate::capture::linear_resample;
use crate::vad::TARGET_SAMPLE_RATE;
use std::path::Path;
use std::process::Command;

/// Release bundles keep both tools next to the application. Developer builds
/// can use a system installation without modifying the application's PATH.
pub fn media_command(tool: &str) -> Command {
    let bundled = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?.join("media-tools");
        Some(dir.join(format!("{tool}{}", std::env::consts::EXE_SUFFIX)))
    });
    match bundled.filter(|file| file.is_file()) {
        Some(file) => Command::new(file),
        None => Command::new(tool),
    }
}
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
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
    let pcm_16khz = if ext == "opus"
        || matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "avi" | "mov" | "wma")
    {
        decode_via_ffmpeg(path, None).or_else(|_| decode_via_symphonia(path))?
    } else {
        decode_via_symphonia(path).or_else(|_| decode_via_ffmpeg(path, None))?
    };

    decoded(pcm_16khz)
}

pub fn audio_streams(path: &Path) -> Vec<String> {
    probe_audio_streams(path).unwrap_or_default()
}

/// A successful probe with zero streams means the video is silent.
/// A failed probe still allows native audio decoding.
pub fn probe_audio_streams(path: &Path) -> Option<Vec<String>> {
    let mut cmd = media_command("ffprobe");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd
        .args([
            "-v",
            "error",
            "-select_streams",
            "a",
            "-show_entries",
            "stream=index,codec_name:stream_tags=language,title",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
    else {
        return None;
    };
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|line| {
                line.split(',')
                    .next()
                    .is_some_and(|v| v.parse::<usize>().is_ok())
            })
            .enumerate()
            .map(|(i, line)| {
                format!(
                    "A{} · {}",
                    i + 1,
                    line.split(',').skip(1).collect::<Vec<_>>().join(" · ")
                )
            })
            .collect(),
    )
}

pub fn decode_audio_stream(path: &Path, index: usize) -> Result<DecodedAudio, DecodeError> {
    decoded(decode_via_ffmpeg(path, Some(index))?)
}

fn decoded(pcm_16khz: Vec<f32>) -> Result<DecodedAudio, DecodeError> {
    if pcm_16khz.is_empty() {
        return Err(DecodeError::Failed("Empty audio stream".into()));
    }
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

    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| DecodeError::Failed(e.to_string()))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| DecodeError::NoAudioTrack(path.display().to_string()))?;
    let track_id = track.id;
    let audio_params = match track.codec_params.as_ref() {
        Some(CodecParameters::Audio(params)) => params.clone(),
        _ => return Err(DecodeError::NoAudioTrack(path.display().to_string())),
    };
    let in_sr = audio_params.sample_rate.unwrap_or(TARGET_SAMPLE_RATE);
    let channels = audio_params
        .channels
        .as_ref()
        .map(|c| c.count())
        .unwrap_or(1);

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&audio_params, &AudioDecoderOptions::default())
        .map_err(|e| DecodeError::Failed(e.to_string()))?;

    let mut mono = Vec::new();
    let mut interleaved = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        if let Ok(decoded) = decoder.decode(&packet) {
            interleaved.clear();
            decoded.copy_to_vec_interleaved::<f32>(&mut interleaved);
            let pkt_channels = decoded.spec().channels().count().max(channels).max(1);
            if pkt_channels <= 1 {
                mono.extend_from_slice(&interleaved);
            } else {
                let inv = 1.0 / pkt_channels as f32;
                for frame in interleaved.chunks_exact(pkt_channels) {
                    mono.push(frame.iter().sum::<f32>() * inv);
                }
            }
        }
    }
    Ok(linear_resample(&mono, in_sr, TARGET_SAMPLE_RATE))
}

fn decode_via_ffmpeg(path: &Path, index: Option<usize>) -> Result<Vec<f32>, DecodeError> {
    let mut cmd = media_command("ffmpeg");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args(["-v", "error", "-i"]).arg(path);
    if let Some(i) = index {
        cmd.arg("-map").arg(format!("0:a:{i}"));
    }
    let output = cmd
        .args(["-ac", "1", "-ar", "16000", "-f", "f32le", "pipe:1"])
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

#[test]
fn select_second_audio_stream() {
    if ["ffmpeg", "ffprobe"]
        .iter()
        .any(|cmd| Command::new(cmd).arg("-version").output().is_err())
    {
        return;
    }
    let path = std::env::temp_dir().join(format!(
        "st-streams-{}-{}.mkv",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let output = media_command("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=16000:cl=mono:d=0.3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=600:duration=0.3",
            "-map",
            "0:a",
            "-map",
            "1:a",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let streams = audio_streams(&path);
    let silent = decode_audio_stream(&path, 0).unwrap();
    let tone = decode_audio_stream(&path, 1).unwrap();
    let _ = std::fs::remove_file(path);
    assert_eq!(streams.len(), 2);
    assert!(silent.pcm_16khz.iter().all(|v| v.abs() < 0.001));
    assert!(tone.pcm_16khz.iter().any(|v| v.abs() > 0.05));
}

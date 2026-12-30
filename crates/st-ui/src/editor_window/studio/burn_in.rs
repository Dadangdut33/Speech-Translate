//! FFmpeg subtitle burn-in (hardcoding) pipeline for the Subtitle Editor Deliver page.
use st_core::{ExportOptions, Transcript, export_burn_in_ass};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum VideoContainer {
    #[default]
    Mp4,
    Mkv,
    Webm,
}

impl VideoContainer {
    pub(super) const ALL: [Self; 3] = [Self::Mp4, Self::Mkv, Self::Webm];

    pub(super) fn ext(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4",
            Self::Mkv => "MKV",
            Self::Webm => "WebM",
        }
    }

    pub(super) fn codec_summary(self) -> &'static str {
        match self {
            Self::Mp4 => "H.264 + AAC",
            Self::Mkv => "H.264 + AAC",
            Self::Webm => "VP9 + Opus",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum VideoQuality {
    High,
    #[default]
    Balanced,
    Compact,
}

impl VideoQuality {
    pub(super) const ALL: [Self; 3] = [Self::High, Self::Balanced, Self::Compact];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Balanced => "Balanced",
            Self::Compact => "Compact",
        }
    }

    pub(super) fn crf(self, container: VideoContainer) -> &'static str {
        match (container, self) {
            (VideoContainer::Webm, Self::High) => "24",
            (VideoContainer::Webm, Self::Balanced) => "30",
            (VideoContainer::Webm, Self::Compact) => "36",
            (_, Self::High) => "18",
            (_, Self::Balanced) => "22",
            (_, Self::Compact) => "28",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum EncodeSpeed {
    Fast,
    #[default]
    Medium,
    Slow,
}

impl EncodeSpeed {
    pub(super) const ALL: [Self; 3] = [Self::Fast, Self::Medium, Self::Slow];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Medium => "Medium",
            Self::Slow => "Slow",
        }
    }

    pub(super) fn x264_preset(self) -> &'static str {
        match self {
            Self::Fast => "veryfast",
            Self::Medium => "medium",
            Self::Slow => "slow",
        }
    }

    pub(super) fn vp9_cpu_used(self) -> &'static str {
        match self {
            Self::Fast => "4",
            Self::Medium => "2",
            Self::Slow => "0",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct BurnInOptions {
    pub enabled: bool,
    pub container: VideoContainer,
    pub quality: VideoQuality,
    pub speed: EncodeSpeed,
    pub include_all_tracks: bool,
}

pub(super) fn is_video_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "mpeg" | "mpg" | "ts" | "wmv"
            )
        })
}

pub(super) fn unique_video_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut target = dir.join(format!("{stem} (subtitled).{ext}"));
    let mut counter = 2usize;
    while target.exists() {
        target = dir.join(format!("{stem} (subtitled {counter}).{ext}"));
        counter += 1;
    }
    target
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn burn_subtitles_into_video(
    video_path: &Path,
    transcript: &Transcript,
    export_opts: &ExportOptions,
    burn: &BurnInOptions,
    audio_index: usize,
    duration_ms: u64,
    dir: &Path,
    stem: &str,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(f32),
) -> Result<PathBuf, String> {
    if !video_path.is_file() {
        return Err("Source video file is missing. Attach the video again in Edit.".into());
    }
    if !is_video_file(video_path) {
        return Err("Burn-in requires a video file (audio-only files cannot be burned).".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create output folder: {e}"))?;

    let abs_input = std::path::absolute(video_path)
        .map_err(|e| format!("Could not resolve video path: {e}"))?;
    let abs_dir =
        std::path::absolute(dir).map_err(|e| format!("Could not resolve output folder: {e}"))?;

    let ext = burn.container.ext();
    let target = unique_video_path(&abs_dir, stem, ext);
    let temp_out = abs_dir.join(format!(".st-burn-{}.{ext}", uuid::Uuid::new_v4().simple()));

    // Write temporary ASS script with an ASCII-only filename in temp_dir and set FFmpeg's cwd
    // to temp_dir so `-vf ass=<filename>` avoids Windows drive-colon & path-escaping issues.
    let temp_dir = std::env::temp_dir();
    let ass_filename = format!("st-burn-{}.ass", uuid::Uuid::new_v4().simple());
    let ass_path = temp_dir.join(&ass_filename);
    let ass_content = export_burn_in_ass(transcript, export_opts, burn.include_all_tracks);
    std::fs::write(&ass_path, ass_content.as_bytes())
        .map_err(|e| format!("Could not write temporary ASS subtitle file: {e}"))?;
    let _ass_guard = TempFileGuard(ass_path);

    let mut cmd = st_audio::decode::media_command("ffmpeg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.current_dir(&temp_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args([
            "-nostdin",
            "-y",
            "-v",
            "error",
            "-progress",
            "pipe:1",
            "-nostats",
            "-i",
        ])
        .arg(&abs_input)
        .args([
            "-map",
            "0:v:0",
            "-map",
            &format!("0:a:{audio_index}?"),
            "-vf",
            &format!("ass={ass_filename}"),
        ]);

    let crf = burn.quality.crf(burn.container);
    match burn.container {
        VideoContainer::Mp4 => {
            cmd.args([
                "-c:v",
                "libx264",
                "-preset",
                burn.speed.x264_preset(),
                "-crf",
                crf,
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
            ]);
        }
        VideoContainer::Mkv => {
            cmd.args([
                "-c:v",
                "libx264",
                "-preset",
                burn.speed.x264_preset(),
                "-crf",
                crf,
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
            ]);
        }
        VideoContainer::Webm => {
            cmd.args([
                "-c:v",
                "libvpx-vp9",
                "-crf",
                crf,
                "-b:v",
                "0",
                "-deadline",
                "good",
                "-cpu-used",
                burn.speed.vp9_cpu_used(),
                "-c:a",
                "libopus",
                "-b:a",
                "128k",
            ]);
        }
    }
    cmd.arg(&temp_out);

    let mut child = cmd
        .spawn()
        .map_err(|_| "Could not start FFmpeg. Restore media-tools or install FFmpeg.".to_owned())?;

    let stderr_handle = child.stderr.take().map(|mut err| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = err.read_to_string(&mut buf);
            buf
        })
    });

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&temp_out);
                return Err("Cancelled".into());
            }
            if let Some(raw_us) = line
                .strip_prefix("out_time_us=")
                .or_else(|| line.strip_prefix("out_time_ms="))
                && let Ok(us) = raw_us.trim().parse::<i64>()
                && us >= 0
                && duration_ms > 0
            {
                let frac = ((us as f64 / 1000.0) / duration_ms as f64).clamp(0.0, 0.99) as f32;
                on_progress(frac);
            }
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("FFmpeg wait failed: {e}"))?;
    let stderr_text = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if cancel.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&temp_out);
        return Err("Cancelled".into());
    }
    if !status.success() {
        let _ = std::fs::remove_file(&temp_out);
        let detail = stderr_text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("FFmpeg exited with an error")
            .trim();
        return Err(format!("Video burn-in failed: {detail}"));
    }

    std::fs::rename(&temp_out, &target).map_err(|e| {
        let _ = std::fs::remove_file(&temp_out);
        format!("Could not save burned video: {e}")
    })?;
    on_progress(1.0);
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use st_core::Segment;

    #[test]
    fn burn_in_renders_subtitled_mp4_when_ffmpeg_available() {
        let mut probe = st_audio::decode::media_command("ffmpeg");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            probe.creation_flags(0x08000000);
        }
        if !probe
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            eprintln!("Skipping burn-in video test: FFmpeg unavailable.");
            return;
        }
        let dir = std::env::temp_dir().join(format!("st-burn-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("input.mp4");
        let mut make_vid = st_audio::decode::media_command("ffmpeg");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            make_vid.creation_flags(0x08000000);
        }
        let ok = make_vid
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=320x180:d=0.4:r=10",
                "-an",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&src)
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }

        let mut tr = Transcript::new("Demo", "en");
        let mut seg = Segment::new(0, 400, "Hardcoded subtitle");
        seg.translated_text = Some("Teks tertanam".into());
        tr.segments.push(seg);

        let burn = BurnInOptions {
            enabled: true,
            container: VideoContainer::Mp4,
            quality: VideoQuality::Balanced,
            speed: EncodeSpeed::Fast,
            include_all_tracks: false,
        };
        let cancel = AtomicBool::new(false);
        let mut seen_progress = false;
        let out = burn_subtitles_into_video(
            &src,
            &tr,
            &ExportOptions {
                bilingual: true,
                ..Default::default()
            },
            &burn,
            0,
            400,
            &dir,
            "Demo - Original",
            &cancel,
            |p| {
                if p > 0.0 {
                    seen_progress = true;
                }
            },
        )
        .unwrap();
        assert!(out.is_file());
        assert!(out.metadata().unwrap().len() > 100);
        assert!(seen_progress);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

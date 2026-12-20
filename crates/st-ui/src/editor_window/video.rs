//! A single seekable FFmpeg pipe follows the editor clock. Decode on demand
//! and keep just the latest frame, including during long scrubs.
use super::*;
use std::{
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
};

use st_core::config::{PreviewQuality, PreviewRate, VideoPreviewConfig as Settings};

fn rate_fps(rate: PreviewRate, original: f64) -> f64 {
    match rate {
        PreviewRate::Five => 5.,
        PreviewRate::Ten => 10.,
        PreviewRate::Twenty => 20.,
        PreviewRate::Original => original,
    }
}

fn parse_rate(text: &str) -> Option<f64> {
    let (n, d) = text.split_once('/')?;
    let fps = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
    (fps.is_finite() && (0.01..=1000.).contains(&fps)).then_some(fps)
}

fn frame_at(position: u64, fps: f64) -> u64 {
    (position as f64 * fps / 1000.).floor() as u64
}

pub(super) fn loading(t: FluentTheme, label: &'static str, animated: bool) -> Div {
    let offset = if animated {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let secs = START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f32();
        0.36 * (1. - (secs * 4.).cos())
    } else {
        0.36
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(6.))
        .bg(t.bg_popup)
        .text_color(t.text_primary)
        .text_xs()
        .child(label)
        .child(
            div()
                .relative()
                .w(px(152.))
                .h(px(3.))
                .rounded_full()
                .bg(t.border_control)
                .child(
                    div()
                        .absolute()
                        .left(relative(offset))
                        .w(relative(0.28))
                        .h_full()
                        .rounded_full()
                        .bg(t.accent),
                ),
        )
}

fn command(program: &str) -> Command {
    let mut cmd = st_audio::decode::media_command(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    cmd
}

#[derive(Clone, Copy)]
struct VideoInfo {
    fps: f64,
    width: u32,
    height: u32,
    duration: u64,
}

fn probe(path: &Path, quality: PreviewQuality) -> Result<VideoInfo, &'static str> {
    if !path.is_file() {
        return Err("Video file missing. Attach the media again.");
    }
    let out=command("ffprobe").args(["-v","error","-select_streams","V:0","-show_entries",
        "stream=width,height,avg_frame_rate,r_frame_rate,sample_aspect_ratio,duration:stream_side_data=rotation:format=duration","-of","json"])
        .arg(path).output().map_err(|_|"Media tools missing. Restore the media-tools folder or install FFmpeg.")?;
    let data: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|_| "Could not read this video.")?;
    let stream = &data["streams"][0];
    let (Some(w), Some(h)) = (stream["width"].as_u64(), stream["height"].as_u64()) else {
        return Err("No video stream found.");
    };
    let sar = stream["sample_aspect_ratio"]
        .as_str()
        .and_then(|v| v.split_once(':'))
        .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
        .filter(|v| v.is_finite() && *v > 0.)
        .unwrap_or(1.);
    let mut ratio = w as f64 * sar / h.max(1) as f64;
    let rotated = stream["side_data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| {
            s["rotation"]
                .as_i64()
                .is_some_and(|r| r.rem_euclid(180) == 90)
        });
    if rotated {
        ratio = ratio.recip();
    }
    let fps = ["avg_frame_rate", "r_frame_rate"]
        .iter()
        .find_map(|key| parse_rate(stream[*key].as_str()?))
        .unwrap_or(20.);
    let (w, h) = match quality {
        PreviewQuality::Original => {
            if w == 0 || h == 0 || w.saturating_mul(h) > 40_000_000 || w.max(h) > 16384 {
                return Err("Original resolution is too large. Choose a smaller preview.");
            }
            if rotated {
                (h as f64, w as f64)
            } else {
                (w as f64, h as f64)
            }
        }
        PreviewQuality::Draft => (480., 270.),
        PreviewQuality::Balanced => (800., 450.),
        PreviewQuality::High => (1280., 720.),
    };
    let width = (h * ratio).round().clamp(2., w) as u32;
    let height = (w / ratio).round().clamp(2., h) as u32;
    let duration = [&stream["duration"], &data["format"]["duration"]]
        .into_iter()
        .find_map(|v| {
            v.as_str()?
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n > 0.)
        })
        .unwrap_or_default();
    Ok(VideoInfo {
        fps,
        width,
        height,
        duration: (duration * 1000.) as u64,
    })
}

struct Decoder {
    child: Child,
    next: u64,
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // Close the pipe first so a decoder behind a launcher also sees EOF.
        drop(self.child.stdout.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Decoder {
    fn open(path: &Path, info: VideoInfo, index: u64, fps: f64) -> Result<Self, &'static str> {
        let filter = format!(
            "fps={}:round=up,scale={}:{}:flags=fast_bilinear,setsar=1",
            fps, info.width, info.height
        );
        let child = command("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-threads",
                "2",
                "-ss",
                &format!("{:.3}", index as f64 / fps),
                "-i",
            ])
            .arg(path)
            .args([
                "-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &filter, "-pix_fmt", "bgra", "-f",
                "rawvideo", "pipe:1",
            ])
            .spawn()
            .map_err(|_| "Could not start FFmpeg. Restore the media-tools folder or check PATH.")?;
        Ok(Self { child, next: index })
    }

    fn frame(&mut self, info: VideoInfo, index: u64) -> Option<Arc<RenderImage>> {
        let mut pixels = image::RgbaImage::new(info.width, info.height);
        let stdout = self.child.stdout.as_mut()?;
        while self.next <= index {
            stdout.read_exact(pixels.as_mut()).ok()?;
            self.next += 1;
        }
        // GPUI's atlas expects BGRA, so FFmpeg already emitted the correct order.
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
    }
}

#[derive(Default)]
struct Output {
    frame: Option<Arc<RenderImage>>,
    status: Option<&'static str>,
    duration: Option<u64>,
    fps: Option<f64>,
}

fn decode(
    path: &Path,
    settings: Settings,
    rx: Receiver<u64>,
    out: &Mutex<Output>,
) -> Result<(), &'static str> {
    let info = probe(path, settings.quality)?;
    let fps = rate_fps(settings.rate, info.fps);
    {
        let mut output = out.lock();
        output.duration = Some(info.duration);
        output.fps = Some(fps);
    }
    let mut decoder: Option<Decoder> = None;
    let mut last = None;
    loop {
        let mut index = match rx.recv_timeout(Duration::from_millis(850)) {
            Ok(i) => i,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {
                decoder = None;
                let Ok(index) = rx.recv() else {
                    return Ok(());
                };
                index
            }
        };
        for newer in rx.try_iter() {
            index = newer;
        }
        index = frame_at(index, fps);
        if info.duration > 0 {
            index =
                index.min(((info.duration as f64 * fps / 1000.).round() as u64).saturating_sub(1));
        }
        if last == Some(index) {
            continue;
        }
        // Reuse the pipe for playback and small steps. Seeking to distant
        // positions should not need to decode the intervening video.
        if decoder
            .as_ref()
            .is_none_or(|d| index < d.next || index - d.next > 12)
        {
            drop(decoder.take());
            decoder = Some(Decoder::open(path, info, index, fps)?);
        }
        if let Some(frame) = decoder.as_mut().and_then(|d| d.frame(info, index)) {
            let mut output = out.lock();
            output.frame = Some(frame);
            output.status = Some("");
            last = Some(index);
        } else {
            decoder = None;
            last = None;
            out.lock().status = Some("Could not decode this frame. Try another position.");
        }
    }
}

struct Worker {
    path: String,
    request: Sender<u64>,
    output: Arc<Mutex<Output>>,
    last_request: Option<u64>,
}

impl Worker {
    fn new(path: String, settings: Settings) -> Self {
        let (request, rx) = mpsc::channel();
        let output = Arc::new(Mutex::new(Output::default()));
        let shared = output.clone();
        let source = path.clone();
        std::thread::spawn(move || {
            if let Err(message) = decode(Path::new(&source), settings, rx, &shared) {
                shared.lock().status = Some(message);
            }
        });
        Self {
            path,
            request,
            output,
            last_request: None,
        }
    }
}

pub(super) struct Stage<'a> {
    pub name: Option<String>,
    pub pos: u64,
    pub duration: u64,
    pub cue: Option<&'a Segment>,
    pub width: f32,
    pub busy: Option<&'static str>,
    pub animated: bool,
}

#[derive(Default)]
pub(super) struct Preview {
    pub(super) settings: Settings,
    fps: Option<f64>,
    worker: Option<Worker>,
    frame: Option<Arc<RenderImage>>,
    status: &'static str,
    bounds: Arc<Mutex<Option<Size<Pixels>>>>,
}

impl Preview {
    pub(super) fn loading_label(&self) -> Option<&'static str> {
        (self.status == "Loading video…").then_some(self.status)
    }

    pub(super) fn pending(&self) -> bool {
        self.worker.as_ref().is_some_and(|worker| {
            let output = worker.output.lock();
            output.frame.is_some() || output.status.is_some() || output.duration.is_some()
        })
    }

    pub(super) fn update(
        &mut self,
        settings: Settings,
        source: Option<&str>,
        position: u64,
        window: &mut Window,
    ) -> Option<u64> {
        let source = source.filter(|s| {
            Path::new(s)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "mp4"
                            | "mov"
                            | "mkv"
                            | "webm"
                            | "avi"
                            | "m4v"
                            | "mpeg"
                            | "mpg"
                            | "ts"
                            | "wmv"
                    )
                })
        });
        let restart =
            self.settings.quality != settings.quality || self.settings.rate != settings.rate;
        self.settings = settings;
        if restart || self.worker.as_ref().map(|w| w.path.as_str()) != source {
            self.fps = None;
            self.worker = source.map(|path| Worker::new(path.to_owned(), settings));
            if let Some(old) = self.frame.take() {
                let _ = window.drop_image(old);
            }
            self.status = if source.is_some() {
                "Loading video…"
            } else {
                ""
            };
        }
        let worker = self.worker.as_mut()?;
        let index = frame_at(position, self.fps.unwrap_or(20.));
        if worker.last_request != Some(index) {
            let _ = worker.request.send(position);
            worker.last_request = Some(index);
        }
        let output = std::mem::take(&mut *worker.output.lock());
        if output.fps.is_some() {
            self.fps = output.fps;
            worker.last_request = None;
        }
        if let Some(status) = output.status {
            self.status = status;
        }
        if let Some(frame) = output.frame
            && let Some(old) = self.frame.replace(frame)
        {
            let _ = window.drop_image(old);
        }
        output.duration
    }

    pub(super) fn stage(
        &self,
        t: FluentTheme,
        stage: Stage<'_>,
        cx: &mut Context<SubtitleEditorWindow>,
    ) -> Div {
        let Stage {
            name,
            pos,
            duration,
            cue,
            width,
            busy,
            animated,
        } = stage;
        let bounds = self.bounds.clone();
        let mut viewer = div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .child(
                canvas(
                    move |b, w, _| {
                        let mut prev = bounds.lock();
                        if *prev != Some(b.size) {
                            *prev = Some(b.size);
                            w.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );
        let mut layer = div().relative().overflow_hidden().flex().flex_col();
        let mut caption_width = width;
        if let Some(frame) = &self.frame {
            if let Some(size) = *self.bounds.lock() {
                let source = frame.size(0);
                let ratio = source.width.0 as f32 / source.height.0 as f32;
                caption_width = f32::from(size.width).min(f32::from(size.height) * ratio);
                layer = layer.w(px(caption_width)).h(px(caption_width / ratio));
            } else {
                layer = layer.size_full();
            }
            layer = layer.child(
                img(frame.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .opacity(if self.settings.hide_video {
                        0.
                    } else {
                        1. - self.settings.dimming.min(100) as f32 / 100.
                    }),
            );
        } else {
            layer = layer.size_full();
        }
        if let Some(seg) = cue.filter(|_| !self.settings.hide_captions) {
            layer = layer.child(SubtitleEditorWindow::caption_preview(
                seg,
                caption_width,
                self.settings.caption_backdrop,
            ));
        }
        viewer = viewer.child(layer);
        if self.settings.show_stats
            && let Some(frame) = &self.frame
        {
            let size = frame.size(0);
            viewer = viewer.child(
                div()
                    .absolute()
                    .bottom(px(6.))
                    .left(px(6.))
                    .bg(rgba(0x000000c0))
                    .px(px(7.))
                    .py(px(3.))
                    .rounded(px(4.))
                    .text_xs()
                    .text_color(rgb(0xffffff))
                    .child(format!(
                        "{} × {}  ·  {:.2} fps target",
                        size.width.0,
                        size.height.0,
                        self.fps.unwrap_or(20.)
                    )),
            );
        }
        if let Some(label) = busy.or_else(|| self.loading_label()) {
            viewer = viewer.child(
                div()
                    .absolute()
                    .top(px(8.))
                    .child(loading(t, label, animated)),
            );
        } else if !self.status.is_empty() {
            viewer = viewer.child(
                div()
                    .absolute()
                    .top(px(8.))
                    .rounded(px(4.))
                    .px(px(8.))
                    .py(px(3.))
                    .bg(rgba(0x000000c0))
                    .text_xs()
                    .text_color(rgb(0xf1f1f1))
                    .child(self.status),
            );
        }
        div()
            .flex_1()
            .min_h(px(68.))
            .rounded(px(6.))
            .overflow_hidden()
            .bg(rgb(0x111111))
            .border_1()
            .border_color(t.border_subtle)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .px(px(10.))
                    .h(px(25.))
                    .items_center()
                    .text_size(px(11.))
                    .text_color(rgb(0xcccccc))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(name.unwrap_or_else(|| "Subtitle preview".into())),
                    )
                    .child(format!("{} / {}", fmt_srt_ts(pos), fmt_srt_ts(duration)))
                    .child(
                        div()
                            .id("preview-fullscreen")
                            .p(px(4.))
                            .cursor_pointer()
                            .rounded(px(3.))
                            .hover(|s| s.bg(rgba(0xffffff22)))
                            .child(fluent_icon("fullscreen", 14., rgb(0xcccccc)))
                            .on_click(cx.listener(|a, _, w, cx| a.toggle_preview(w, cx))),
                    )
                    .child(
                        div()
                            .id("video-settings")
                            .cursor_pointer()
                            .p(px(4.))
                            .rounded(px(3.))
                            .hover(|s| s.bg(rgba(0xffffff22)))
                            .child(fluent_icon("settings", 14., rgb(0xcccccc)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                                    this.preview_menu(e.position, w, cx)
                                }),
                            ),
                    ),
            )
            .child(viewer)
            .when(self.settings.show_opacity, |d| {
                let opacity = 100 - self.settings.dimming.min(100);
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .px(px(10.))
                        .gap(px(10.))
                        .h(px(30.))
                        .flex_shrink_0()
                        .text_xs()
                        .bg(t.bg_card)
                        .text_color(t.text_secondary)
                        .child("Video opacity")
                        .child(div().flex_1().child(fluent_slider(
                            "preview-opacity",
                            t,
                            opacity as f32 / 100.,
                            cx.listener(|a, val: &f32, _, cx| {
                                {
                                    let mut s = a.state.lock();
                                    s.config.video_preview.dimming =
                                        100 - (val.clamp(0., 1.) * 100.).round() as u8;
                                    s.config.video_preview.hide_video = false;
                                    s.mark_save_dirty();
                                }
                                cx.notify();
                            }),
                        )))
                        .child(div().w(px(38.)).text_right().child(format!("{opacity}%"))),
                )
            })
    }
}
impl SubtitleEditorWindow {
    pub(super) fn toggle_preview(&self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        w.defer(cx, |w, _| w.toggle_fullscreen());
    }

    pub(super) fn preview_menu(&self, pos: Point<Pixels>, w: &Window, cx: &mut Context<Self>) {
        let cfg = self.video.settings;
        let state = self.state.clone();
        let options = [
            (
                "draft",
                "Draft · up to 480 × 270",
                cfg.quality == PreviewQuality::Draft,
            ),
            (
                "balanced",
                "Balanced · up to 800 × 450",
                cfg.quality == PreviewQuality::Balanced,
            ),
            (
                "high",
                "High · up to 1280 × 720",
                cfg.quality == PreviewQuality::High,
            ),
            (
                "original",
                "Original resolution",
                cfg.quality == PreviewQuality::Original,
            ),
            (
                "native",
                "Original frame rate",
                cfg.rate == PreviewRate::Original,
            ),
            ("five", "Playback · 5 fps", cfg.rate == PreviewRate::Five),
            ("ten", "Playback · 10 fps", cfg.rate == PreviewRate::Ten),
            (
                "twenty",
                "Playback · 20 fps",
                cfg.rate == PreviewRate::Twenty,
            ),
            ("video", "Show video", !cfg.hide_video),
            ("opacity", "Video opacity slider", cfg.show_opacity),
            (
                "backdrop",
                "Caption background · preview only",
                cfg.caption_backdrop,
            ),
            ("captions", "Show subtitles", !cfg.hide_captions),
            ("stats", "Show preview resolution and rate", cfg.show_stats),
        ]
        .into_iter()
        .map(|(id, name, on)| DropdownOption::simple(id, name, on))
        .collect();
        DropdownPopupWindow::open(
            self.state.clone(),
            DropdownRequest {
                screen_origin: crate::dropdown_window::popup_at_pointer(w, pos),
                width: 272.,
                max_height: 450.,
                searchable: false,
                options,
                on_select: Arc::new(move |id| {
                    let mut s = state.lock();
                    let cfg = &mut s.config.video_preview;
                    match id.as_str() {
                        "original" => cfg.quality = PreviewQuality::Original,
                        "native" => cfg.rate = PreviewRate::Original,
                        "video" => cfg.hide_video = !cfg.hide_video,
                        "opacity" => cfg.show_opacity = !cfg.show_opacity,
                        "backdrop" => cfg.caption_backdrop = !cfg.caption_backdrop,
                        "draft" => cfg.quality = PreviewQuality::Draft,
                        "balanced" => cfg.quality = PreviewQuality::Balanced,
                        "high" => cfg.quality = PreviewQuality::High,
                        "five" => cfg.rate = PreviewRate::Five,
                        "ten" => cfg.rate = PreviewRate::Ten,
                        "twenty" => cfg.rate = PreviewRate::Twenty,
                        "captions" => cfg.hide_captions = !cfg.hide_captions,
                        "stats" => cfg.show_stats = !cfg.show_stats,
                        _ => return,
                    }
                    s.mark_save_dirty();
                    s.notify_ui();
                }),
            },
            cx,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::{Mutex, Output, command, decode, mpsc, probe};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    #[test]
    fn silent_mp4_seeks_both_directions() {
        if ["ffmpeg", "ffprobe"].into_iter().any(|name| {
            !command(name)
                .arg("-version")
                .output()
                .is_ok_and(|out| out.status.success())
        }) {
            eprintln!("Skipping local video integration test. FFmpeg is unavailable.");
            return;
        }
        let path = std::env::temp_dir().join(format!("st-preview-{}.mp4", uuid::Uuid::new_v4()));
        let result=command("ffmpeg").args(["-v","error","-f","lavfi","-i",
            "color=c=red:s=160x90:d=0.5:r=20[a];color=c=blue:s=160x90:d=0.5:r=20[b];[a][b]concat=n=2:v=1:a=0",
            "-an","-c:v","mpeg4"]).arg(&path).output().unwrap();
        assert!(result.status.success());
        let info = probe(&path, Default::default()).unwrap();
        assert_eq!((info.width, info.height, info.duration), (800, 450, 1000));
        let original = probe(&path, super::PreviewQuality::Original).unwrap();
        assert_eq!(
            (original.width, original.height, original.fps),
            (160, 90, 20.)
        );
        assert_eq!(
            super::frame_at(1001, super::parse_rate("30000/1001").unwrap()),
            30
        );
        assert_eq!(super::parse_rate("0/0"), None);
        let draft = probe(&path, super::PreviewQuality::Draft).unwrap();
        assert_eq!((draft.width, draft.height), (480, 270));
        assert_eq!(st_audio::decode::probe_audio_streams(&path), Some(vec![]));
        let (tx, rx) = mpsc::channel();
        let output = Arc::new(Mutex::new(Output::default()));
        let sink = output.clone();
        let file = path.clone();
        let worker = std::thread::spawn(move || decode(&file, Default::default(), rx, &sink));
        for (index, red) in [(0, true), (50, true), (550, false), (0, true)] {
            tx.send(index).unwrap();
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                if let Some(frame) = output.lock().frame.take() {
                    let bgra = frame.as_bytes(0).unwrap();
                    assert_eq!(bgra[2] > bgra[0], red);
                    break;
                }
                assert!(Instant::now() < deadline, "timed out at frame {index}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        drop(tx);
        worker.join().unwrap().unwrap();
        // A Windows PATH shim can exit just before its FFmpeg child releases
        // the input. Retry sharing violations only, with a bounded deadline.
        let deadline = Instant::now() + Duration::from_secs(2);
        while let Err(err) = std::fs::remove_file(&path) {
            assert!(
                cfg!(windows) && err.raw_os_error() == Some(32) && Instant::now() < deadline,
                "could not remove preview fixture: {err}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

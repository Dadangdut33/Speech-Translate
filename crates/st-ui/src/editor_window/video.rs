//! A single seekable FFmpeg pipe follows the editor clock. Decode on demand
//! and keep just the latest frame, including during long scrubs.
use super::*;
use std::{
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
};

use st_core::config::{
    PreviewCaptionSource, PreviewQuality, PreviewRate, VideoPreviewConfig as Settings,
};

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

pub(super) struct Stage {
    pub name: Option<String>,
    pub fullscreen: Option<Size<Pixels>>,
    pub pos: u64,
    pub duration: u64,
    pub layers: Vec<preview_captions::PreviewCaptionLayer>,
    pub other_tracks_count: usize,
    pub width: f32,
    pub busy: Option<&'static str>,
    pub animated: bool,
}

#[derive(Default)]
pub(super) struct Preview {
    pub(super) settings: Settings,
    pub(super) menu: Option<Point<Pixels>>,
    menu_scroll: ScrollHandle,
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
        stage: Stage,
        cx: &mut Context<SubtitleEditorWindow>,
    ) -> Div {
        let Stage {
            name,
            fullscreen,
            pos,
            duration,
            layers,
            other_tracks_count,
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
            if let Some(size) = fullscreen.or(*self.bounds.lock()) {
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
        if !self.settings.hide_captions && !layers.is_empty() {
            layer = layer.child(preview_captions::render_preview_layers(
                &layers,
                caption_width,
                self.settings.caption_backdrop,
            ));
        }
        viewer = viewer.child(layer);
        let title = if self.settings.show_stats
            && let Some(frame) = &self.frame
        {
            let size = frame.size(0);
            format!(
                "{} × {}  ·  {:.2} fps target",
                size.width.0,
                size.height.0,
                self.fps.unwrap_or(20.)
            )
        } else {
            name.unwrap_or_else(|| "Subtitle preview".into())
        };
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
        if let Some(size) = fullscreen {
            return viewer.flex_none().w(size.width).h(size.height).bg(rgb(0));
        }
        let src_mode = self.settings.caption_source;
        let captions_on = !self.settings.hide_captions;
        let show_other = self.settings.show_other_tracks;
        let src_btn = |id: &'static str,
                       sel: &'static str,
                       label: &'static str,
                       target: PreviewCaptionSource,
                       cx: &mut Context<SubtitleEditorWindow>| {
            let active = captions_on && src_mode == target;
            div()
                .id(id)
                .debug_selector(move || sel.into())
                .px(px(6.))
                .h(px(19.))
                .rounded(px(3.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(10.5))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .bg(if active {
                    t.accent.opacity(0.24)
                } else {
                    rgba(0x00000000)
                })
                .text_color(if active { rgb(0xffffff) } else { rgb(0xaaaaaa) })
                .hover(|s| s.bg(rgba(0xffffff20)))
                .child(label)
                .on_click(cx.listener(move |a, _, _, cx| {
                    {
                        let mut s = a.state.lock();
                        s.config.video_preview.caption_source = target;
                        s.config.video_preview.hide_captions = false;
                        s.mark_save_dirty();
                    }
                    cx.notify();
                }))
        };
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
                    .gap(px(6.))
                    .px(px(8.))
                    .h(px(27.))
                    .items_center()
                    .text_size(px(11.))
                    .text_color(rgb(0xcccccc))
                    .child(div().flex_1().min_w(px(0.)).truncate().child(title))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .p(px(1.5))
                            .rounded(px(4.))
                            .bg(rgba(0xffffff12))
                            .child(src_btn(
                                "pv-src-sub",
                                "preview-src-sub",
                                "Sub",
                                PreviewCaptionSource::SubtitleOnly,
                                cx,
                            ))
                            .child(src_btn(
                                "pv-src-tl",
                                "preview-src-tl",
                                "TL",
                                PreviewCaptionSource::TranslationOnly,
                                cx,
                            ))
                            .child(src_btn(
                                "pv-src-both",
                                "preview-src-both",
                                "Both",
                                PreviewCaptionSource::Both,
                                cx,
                            )),
                    )
                    .when(other_tracks_count > 0, |d| {
                        d.child(
                            div()
                                .id("pv-other-tracks")
                                .debug_selector(|| "preview-other-tracks".into())
                                .px(px(6.))
                                .h(px(20.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .text_size(px(10.5))
                                .bg(if show_other && captions_on {
                                    rgba(0xa78bfa38)
                                } else {
                                    rgba(0xffffff10)
                                })
                                .text_color(if show_other && captions_on {
                                    rgb(0xddd6fe)
                                } else {
                                    rgb(0x999999)
                                })
                                .hover(|s| s.bg(rgba(0xffffff22)))
                                .child(format!("+{other_tracks_count}"))
                                .on_click(cx.listener(|a, _, _, cx| {
                                    {
                                        let mut s = a.state.lock();
                                        s.config.video_preview.show_other_tracks =
                                            !s.config.video_preview.show_other_tracks;
                                        s.mark_save_dirty();
                                    }
                                    cx.notify();
                                })),
                        )
                    })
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
                            .debug_selector(|| "video-settings".into())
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
    }
}

impl SubtitleEditorWindow {
    pub(super) fn toggle_preview(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.video.menu = None;
        w.focus(&self.focus, cx);
        w.defer(cx, |w, _| w.toggle_fullscreen());
    }

    pub(super) fn preview_menu(
        &mut self,
        pos: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.video.menu = Some(pos);
        self.video.menu_scroll.set_offset(point(px(0.), px(0.)));
        w.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn preview_controls(
        &self,
        t: FluentTheme,
        pos: Point<Pixels>,
        size: Size<Pixels>,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let cfg = self.video.settings;
        let width = (f32::from(size.width) - 16.).clamp(1., 354.);
        let height = (f32::from(size.height) - 16.).clamp(1., 496.);
        let left = f32::from(pos.x)
            .min(f32::from(size.width) - width - 8.)
            .max(0.);
        let top = f32::from(pos.y)
            .min(f32::from(size.height) - height - 8.)
            .max(0.);
        let heading = |name: &'static str| {
            div()
                .text_color(t.text_secondary)
                .font_weight(FontWeight::SEMIBOLD)
                .child(name)
        };
        let row = || div().flex().items_center().gap(px(6.));
        let rule = || div().h(px(1.)).flex_shrink_0().bg(t.border_subtle);
        let change = |id: &'static str| {
            cx.listener(move |a: &mut Self, _: &ClickEvent, _, cx| {
                {
                    let mut s = a.state.lock();
                    let p = &mut s.config.video_preview;
                    match id {
                        "Draft" => p.quality = PreviewQuality::Draft,
                        "Balanced" => p.quality = PreviewQuality::Balanced,
                        "High" => p.quality = PreviewQuality::High,
                        "Original" => p.quality = PreviewQuality::Original,
                        "5 fps" => p.rate = PreviewRate::Five,
                        "10 fps" => p.rate = PreviewRate::Ten,
                        "20 fps" => p.rate = PreviewRate::Twenty,
                        "Source" => p.rate = PreviewRate::Original,
                        "Video" => p.hide_video = !p.hide_video,
                        "Subtitles" => p.hide_captions = !p.hide_captions,
                        "Other tracks" => p.show_other_tracks = !p.show_other_tracks,
                        "Caption background" => p.caption_backdrop = !p.caption_backdrop,
                        "Statistics" => p.show_stats = !p.show_stats,
                        "Reset opacity" => p.dimming = 0,
                        "Subtitle only" => {
                            p.caption_source = PreviewCaptionSource::SubtitleOnly;
                            p.hide_captions = false;
                        }
                        "Translation only" => {
                            p.caption_source = PreviewCaptionSource::TranslationOnly;
                            p.hide_captions = false;
                        }
                        "Both tracks" => {
                            p.caption_source = PreviewCaptionSource::Both;
                            p.hide_captions = false;
                        }
                        _ => return,
                    }
                    s.mark_save_dirty();
                }
                cx.notify();
            })
        };
        let choice = |label: &'static str, on: bool| {
            fluent_btn(t, false)
                .id(label)
                .flex_1()
                .px(px(4.))
                .h(px(28.))
                .when(on, |el| {
                    el.bg(t.accent.opacity(0.12))
                        .border_color(t.accent)
                        .text_color(t.accent)
                })
                .child(label)
                .on_click(change(label))
        };
        let check = |label: &'static str, on: bool| {
            div()
                .id(label)
                .flex_1()
                .child(fluent_checkbox(t, on, label))
                .on_click(change(label))
        };
        let opacity = 100 - cfg.dimming.min(100);
        let body = div()
            .id("preview-options-scroll")
            .overflow_y_scroll()
            .track_scroll(&self.video.menu_scroll)
            .px(px(16.))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                row()
                    .child(fluent_icon("settings", 16., t.accent))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Video preview"),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("view-mode")
                            .px(px(8.))
                            .h(px(26.))
                            .child(fluent_icon("fullscreen", 13., t.text_primary))
                            .child(if fullscreen {
                                "Exit fullscreen"
                            } else {
                                "Fullscreen"
                            })
                            .on_click(cx.listener(|a, _, w, cx| a.toggle_preview(w, cx))),
                    ),
            )
            .child(rule())
            .child(heading("Resolution"))
            .child(
                row().children(
                    [
                        ("Draft", PreviewQuality::Draft),
                        ("Balanced", PreviewQuality::Balanced),
                        ("High", PreviewQuality::High),
                        ("Original", PreviewQuality::Original),
                    ]
                    .into_iter()
                    .map(|(label, value)| choice(label, cfg.quality == value)),
                ),
            )
            .child(heading("Frame rate"))
            .child(
                row().children(
                    [
                        ("5 fps", PreviewRate::Five),
                        ("10 fps", PreviewRate::Ten),
                        ("20 fps", PreviewRate::Twenty),
                        ("Source", PreviewRate::Original),
                    ]
                    .into_iter()
                    .map(|(label, value)| choice(label, cfg.rate == value)),
                ),
            )
            .child(rule())
            .child(
                row()
                    .child(heading("Video opacity"))
                    .child(div().flex_1())
                    .child(format!("{opacity}%"))
                    .child(
                        div()
                            .id("reset-opacity")
                            .cursor_pointer()
                            .text_color(t.accent)
                            .child("Reset")
                            .on_click(change("Reset opacity")),
                    ),
            )
            .child(
                div().flex().w_full().child(
                    fluent_slider(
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
                    )
                    .debug_selector(|| "preview-opacity".into()),
                ),
            )
            .child(rule())
            .child(heading("Caption tracks"))
            .child(
                row().children(
                    [
                        (
                            "Subtitle only",
                            "Subtitle",
                            PreviewCaptionSource::SubtitleOnly,
                        ),
                        (
                            "Translation only",
                            "Translation",
                            PreviewCaptionSource::TranslationOnly,
                        ),
                        ("Both tracks", "Both", PreviewCaptionSource::Both),
                    ]
                    .into_iter()
                    .map(|(action_id, label, value)| {
                        let on = !cfg.hide_captions && cfg.caption_source == value;
                        fluent_btn(t, false)
                            .id(action_id)
                            .flex_1()
                            .px(px(4.))
                            .h(px(28.))
                            .when(on, |el| {
                                el.bg(t.accent.opacity(0.12))
                                    .border_color(t.accent)
                                    .text_color(t.accent)
                            })
                            .child(label)
                            .on_click(change(action_id))
                    }),
                ),
            )
            .child(rule())
            .child(heading("Show in preview"))
            .child(
                row()
                    .child(check("Video", !cfg.hide_video))
                    .child(check("Subtitles", !cfg.hide_captions)),
            )
            .child(
                row()
                    .child(check("Other tracks", cfg.show_other_tracks))
                    .child(check("Caption background", cfg.caption_backdrop)),
            )
            .child(row().child(check("Statistics", cfg.show_stats)))
            .child(
                div()
                    .text_color(t.text_muted)
                    .child("These settings affect playback only."),
            );
        div()
            .id("preview-options")
            .on_mouse_move(|ev, w, cx| {
                if !handle_scrollbar_drag_move(ev, w) {
                    handle_slider_drag_move(ev, w, cx);
                }
                cx.stop_propagation();
            })
            .on_mouse_up(MouseButton::Left, |_, _, cx| {
                end_slider_drag();
                end_scrollbar_drag();
                cx.stop_propagation();
            })
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|a, _, _, cx| {
                    a.video.menu = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|a, _, _, cx| {
                    a.video.menu = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("preview-panel")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(width))
                    .max_h(px(height))
                    .flex()
                    .flex_col()
                    .text_xs()
                    .text_color(t.text_primary)
                    .bg(t.bg_popup)
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border_control)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(body)
                    .child(fluent_v_scrollbar(t, &self.video.menu_scroll)),
            )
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

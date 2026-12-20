//! A single seekable FFmpeg pipe follows the editor clock. Decode on demand
//! and keep just the latest frame, including during long scrubs.
use super::*;
use std::{
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
};

const STEP_MS: u64 = 50;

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
    width: u32,
    height: u32,
    duration: u64,
}

fn probe(path: &Path) -> Result<VideoInfo, &'static str> {
    if !path.is_file() {
        return Err("Video file missing. Attach the media again.");
    }
    let out=command("ffprobe").args(["-v","error","-select_streams","V:0","-show_entries",
        "stream=width,height,sample_aspect_ratio,duration:stream_side_data=rotation:format=duration","-of","json"])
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
    if stream["side_data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| {
            s["rotation"]
                .as_i64()
                .is_some_and(|r| r.rem_euclid(180) == 90)
        })
    {
        ratio = ratio.recip();
    }
    let width = (450. * ratio).round().clamp(2., 800.) as u32;
    let height = (800. / ratio).round().clamp(2., 450.) as u32;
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
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Decoder {
    fn open(path: &Path, info: VideoInfo, index: u64) -> Result<Self, &'static str> {
        let filter = format!(
            "fps={}:round=up,scale={}:{}:flags=fast_bilinear,setsar=1",
            1000 / STEP_MS,
            info.width,
            info.height
        );
        let child = command("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-threads",
                "2",
                "-ss",
                &format!("{:.3}", index as f64 * STEP_MS as f64 / 1000.),
                "-i",
            ])
            .arg(path)
            .args([
                "-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &filter, "-pix_fmt", "bgra", "-f",
                "rawvideo", "pipe:1",
            ])
            .spawn()
            .map_err(|_| "Could not start ffmpeg. Install it and check PATH.")?;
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
}

fn decode(path: &Path, rx: Receiver<u64>, out: &Mutex<Output>) -> Result<(), &'static str> {
    let info = probe(path)?;
    out.lock().duration = Some(info.duration);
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
        if info.duration > 0 {
            index = index.min(info.duration.saturating_sub(STEP_MS) / STEP_MS);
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
            decoder = Some(Decoder::open(path, info, index)?);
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
    fn new(path: String) -> Self {
        let (request, rx) = mpsc::channel();
        let output = Arc::new(Mutex::new(Output::default()));
        let shared = output.clone();
        let source = path.clone();
        std::thread::spawn(move || {
            if let Err(message) = decode(Path::new(&source), rx, &shared) {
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

#[derive(Default)]
pub(super) struct Preview {
    worker: Option<Worker>,
    frame: Option<Arc<RenderImage>>,
    status: &'static str,
    bounds: Arc<Mutex<Option<Size<Pixels>>>>,
}

impl Preview {
    pub(super) fn pending(&self) -> bool {
        self.worker.as_ref().is_some_and(|worker| {
            let output = worker.output.lock();
            output.frame.is_some() || output.status.is_some() || output.duration.is_some()
        })
    }

    pub(super) fn update(
        &mut self,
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
        if self.worker.as_ref().map(|w| w.path.as_str()) != source {
            self.worker = source.map(|path| Worker::new(path.to_owned()));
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
        let index = position / STEP_MS;
        if worker.last_request != Some(index) {
            let _ = worker.request.send(index);
            worker.last_request = Some(index);
        }
        let output = std::mem::take(&mut *worker.output.lock());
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
        name: Option<String>,
        pos: u64,
        duration: u64,
        cue: Option<&Segment>,
        width: f32,
    ) -> Div {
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
                    .object_fit(ObjectFit::Contain),
            );
        } else {
            layer = layer.size_full();
        }
        if let Some(seg) = cue {
            layer = layer.child(SubtitleEditorWindow::caption_preview(seg, caption_width));
        }
        viewer = viewer.child(layer);
        if !self.status.is_empty() {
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
                    .child(format!("{} / {}", fmt_srt_ts(pos), fmt_srt_ts(duration))),
            )
            .child(viewer)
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
        let info = probe(&path).unwrap();
        assert_eq!((info.width, info.height, info.duration), (800, 450, 1000));
        assert_eq!(st_audio::decode::probe_audio_streams(&path), Some(vec![]));
        let (tx, rx) = mpsc::channel();
        let output = Arc::new(Mutex::new(Output::default()));
        let sink = output.clone();
        let file = path.clone();
        let worker = std::thread::spawn(move || decode(&file, rx, &sink));
        for (index, red) in [(0, true), (1, true), (11, false), (0, true)] {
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
        std::fs::remove_file(path).unwrap();
    }
}

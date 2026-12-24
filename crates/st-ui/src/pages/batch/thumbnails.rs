use crate::fluent::*;
use crate::state::AppState;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default, Clone)]
pub(crate) struct Thumbnails {
    cache: Arc<Mutex<std::collections::HashMap<PathBuf, Option<Arc<Image>>>>>,
}
impl Thumbnails {
    pub(crate) fn ready_count(&self) -> usize {
        self.cache.lock().values().filter(|v| v.is_some()).count()
    }

    pub(crate) fn get(&self, path: PathBuf, st: &Arc<Mutex<AppState>>) -> Option<Arc<Image>> {
        let mut cache = self.cache.lock();
        if let Some(result) = cache.get(&path) {
            return result.clone();
        }
        if cache.len() >= 160 {
            cache.clear();
        }
        cache.insert(path.clone(), None);
        drop(cache);
        let images = self.cache.clone();
        let rt = st.lock().tokio_rt.clone();
        let weak = Arc::downgrade(st);
        rt.spawn(async move {
            static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
            let Ok(permit) = LIMIT.acquire().await else {
                return;
            };
            let source = path.clone();
            let image = tokio::task::spawn_blocking(move || thumbnail(&source))
                .await
                .ok()
                .flatten();
            drop(permit);
            if let Some(image) = image {
                images.lock().insert(path, Some(Arc::new(image)));
                if let Some(state) = weak.upgrade() {
                    state.lock().notify_ui();
                }
            }
        });
        None
    }
}

fn thumbnail(path: &std::path::Path) -> Option<Image> {
    if !path.is_file() {
        return None;
    }
    // Attached cover art is also a video stream in FFmpeg.
    let mut cmd = st_audio::decode::media_command("ffmpeg");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .args(["-nostdin", "-v", "error", "-threads", "1", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            "scale=384:216:force_original_aspect_ratio=decrease",
            "-f",
            "image2pipe",
            "-c:v",
            "mjpeg",
            "pipe:1",
        ])
        .output()
        .ok()?;
    (out.status.success() && !out.stdout.is_empty())
        .then(|| Image::from_bytes(ImageFormat::Jpeg, out.stdout))
}

pub(crate) fn media_preview(t: FluentTheme, cover: Option<Arc<Image>>, subtitle: bool) -> Div {
    div()
        .rounded(px(6.0))
        .overflow_hidden()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.bg_input)
        .when(cover.is_none(), |d| {
            d.child(fluent_icon(
                if subtitle { "editor" } else { "waveform" },
                28.0,
                t.accent,
            ))
        })
        .when_some(cover, |d, image| {
            d.child(img(image).size_full().object_fit(ObjectFit::Cover))
        })
}

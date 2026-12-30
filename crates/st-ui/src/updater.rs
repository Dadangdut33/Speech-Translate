//! Only installed Windows builds can replace themselves. A verified download
//! is inert until the user explicitly chooses Upgrade now.
use crate::{
    AppState, SpeechTranslateApp, VERSION,
    state::{InfoSeverity, UiEvent, UpdaterState},
};
use parking_lot::Mutex;
use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
};

const REPO: &str = "Dadangdut33/Speech-Translate";
const SETUP: &str = "speech-translate-windows-x64-setup.exe";
type Shared = Arc<Mutex<AppState>>;

fn installed_dir() -> Option<PathBuf> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return None;
    }
    let dir = std::env::current_exe().ok()?.parent()?.to_owned();
    dir.join("installed.txt").is_file().then_some(dir)
}

fn select(list: &[Value], current: &Version, installed: bool) -> UpdaterState {
    let mut u = UpdaterState::default();
    let best = list
        .iter()
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
            if r["draft"] != false
                || (current.pre.is_empty() && (!version.pre.is_empty() || r["prerelease"] == true))
            {
                return None;
            }
            Some((version, tag, r))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0));
    let Some((ver, tag, r)) = best else {
        u.status_text = "No published releases found for this channel.".into();
        return u;
    };
    if !ver.cmp_precedence(current).is_gt() {
        u.status_text = format!("You're up to date · v{current}");
        return u;
    }
    u.update_available = true;
    u.latest_version = Some(ver.to_string());
    u.release_url = format!("https://github.com/{REPO}/releases/tag/{tag}");
    // The generated release body continues with platform download tables and shell commands.
    // About already has native update controls. Preserve the full body of legacy releases.
    let body = r["body"].as_str().unwrap_or_default();
    u.release_notes = match body.split_once("<!-- end-highlights -->") {
        Some((changes, _)) => changes
            .lines()
            .filter(|line| !line.starts_with("## What's new in "))
            .map(|line| line.strip_prefix("### ").unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n"),
        None => body.to_owned(),
    }
    .trim()
    .to_owned();
    u.status_text =
        format!("Version {ver} is available. Open the release page to update this installation.");
    if installed
        && let Some(asset) = r["assets"].as_array().and_then(|items| {
            items
                .iter()
                .find(|a| a["name"] == SETUP && a["state"] == "uploaded")
        })
        && let Some(bytes) = asset["size"].as_u64().filter(|n| *n > 0)
        && let Some(hash) = asset["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        u.download_url = Some(format!(
            "https://github.com/{REPO}/releases/download/{tag}/{SETUP}"
        ));
        u.bytes_total = Some(bytes);
        u.digest = Some(hash.to_ascii_lowercase());
        u.status_text = format!(
            "Version {ver} is available · {:.1} MB",
            bytes as f64 / 1048576.
        );
    }
    u
}

async fn verified(path: &Path, u: &UpdaterState) -> bool {
    let Ok(mut f) = fs::File::open(path).await else {
        return false;
    };
    if f.metadata().await.ok().map(|m| m.len()) != u.bytes_total {
        return false;
    }
    let mut buf = vec![0; 128 * 1024];
    let mut hash = Sha256::new();
    loop {
        match f.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => hash.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    Some(hex::encode(hash.finalize())) == u.digest
}

fn cached(cache: &Path, u: &UpdaterState) -> Option<PathBuf> {
    Some(cache.join("updates").join(u.digest.as_ref()?).join(SETUP))
}

fn ready(u: &mut UpdaterState) {
    u.completed = true;
    u.downloading = false;
    u.bytes_done = u.bytes_total.unwrap_or_default();
    u.status_text =
        "Installer verified. Upgrade now will close and restart Speech Translate.".into();
}

fn client() -> Result<reqwest::Client, &'static str> {
    reqwest::Client::builder()
        .user_agent(format!("Speech-Translate/{VERSION}"))
        .https_only(true)
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(45))
        .build()
        .map_err(|_| "Couldn't initialize the update client.")
}

async fn check(cache: PathBuf) -> Result<UpdaterState, &'static str> {
    let current = Version::parse(VERSION).map_err(|_| "Invalid application version.")?;
    let list = client()?
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases?per_page=100"
        ))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Couldn't reach GitHub Releases. Check your connection or try again later.")?
        .json::<Vec<Value>>()
        .await
        .map_err(|_| "Couldn't read GitHub release information.")?;
    let mut u = select(&list, &current, installed_dir().is_some());
    if let Some(path) = cached(&cache, &u)
        && verified(&path, &u).await
    {
        ready(&mut u);
    }
    Ok(u)
}

async fn download(state: &Shared, u: &UpdaterState, path: &Path) -> Result<(), &'static str> {
    if verified(path, u).await {
        return Ok(());
    }
    let url = u
        .download_url
        .as_ref()
        .ok_or("No installer for this platform.")?;
    let io = "Couldn't write the installer. Check disk space and cache permissions.";
    fs::create_dir_all(path.parent().ok_or(io)?)
        .await
        .map_err(|_| io)?;
    let response = client()?
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Download failed. Retry or open the release page.")?;
    receive(state, u, path, response).await
}

async fn receive(
    state: &Shared,
    u: &UpdaterState,
    path: &Path,
    mut response: reqwest::Response,
) -> Result<(), &'static str> {
    let io = "Couldn't write the installer. Check disk space and cache permissions.";
    let total = u.bytes_total.ok_or("Missing installer size.")?;
    let partial = path.with_extension("part");
    let start = Instant::now();
    let mut last = start;
    let mut done = 0;
    let mut file = fs::File::create(&partial).await.map_err(|_| io)?;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Download interrupted. Retry to start again.")?
    {
        done += chunk.len() as u64;
        if done > total {
            return Err("Installer exceeds its published size.");
        }
        file.write_all(&chunk).await.map_err(|_| io)?;
        if last.elapsed() >= Duration::from_millis(120) || done == total {
            last = Instant::now();
            let mut s = state.lock();
            let u = &mut s.updater;
            u.bytes_done = done;
            u.elapsed_secs = start.elapsed().as_secs();
            u.eta_secs = (done > 0).then(|| {
                (start.elapsed().as_secs_f64() * (total - done) as f64 / done as f64).ceil() as u64
            });
            if done == total {
                u.status_text = "Verifying installer…".into();
            }
            s.notify_ui();
        }
    }
    file.flush().await.map_err(|_| io)?;
    drop(file);
    if !verified(&partial, u).await {
        return Err("Installer verification failed. Download again or open the release page.");
    }
    fs::rename(partial, path).await.map_err(|_| io)
}

impl AppState {
    pub(crate) fn upgrade_blocker(&self) -> Option<&'static str> {
        if self.is_recording || self.batch_running || !self.active_downloads.is_empty() {
            Some("Stop recording and finish active jobs before upgrading.")
        } else if self.editor.dirty()
            || self.editor.saving
            || self.editor.importing
            || self.editor.opening_project.is_some()
        {
            Some("Finish editing and save your project before upgrading.")
        } else {
            None
        }
    }
}
fn launch(path: &Path) -> Result<(), &'static str> {
    let dir = installed_dir().ok_or("This installation requires a manual update.")?;
    std::process::Command::new(path)
        .args(["/SILENT", "/NORESTART", "/STUPDATE=1"])
        .arg(format!("/DIR={}", dir.display()))
        .spawn()
        .map_err(|_| "Couldn't launch setup. Retry or open the release page.")?;
    Ok(())
}

impl SpeechTranslateApp {
    pub fn check_for_updates(&self, manual: bool) {
        let state = self.state.clone();
        let (rt, cache) = {
            let mut s = state.lock();
            if s.updater.checking || s.updater.downloading || s.updater.installing {
                return;
            }
            s.updater.checking = true;
            s.updater.status_text = "Checking releases and cached installers…".into();
            s.log_event("INFO", "updater", "Checking GitHub Releases");
            (s.tokio_rt.clone(), s.paths.cache_dir.clone())
        };
        rt.spawn(async move {
            let result = check(cache).await;
            let mut s = state.lock();
            match result {
                Ok(u) => {
                    s.log_event("INFO", "updater", &u.status_text);
                    if let Some(v) = u.latest_version.as_deref().filter(|_| !manual) {
                        s.set_notice(
                            InfoSeverity::Info,
                            format!("Speech Translate v{v} available. See About for release notes and update options."),
                        );
                    }
                    s.updater = u;
                }
                Err(err) => {
                    s.updater.checking = false;
                    s.updater.status_text = err.into();
                    s.log_event("WARN", "updater", err);
                }
            }
            s.notify_ui();
        });
    }

    pub(crate) fn run_update(&self, upgrade: bool) {
        let state = self.state.clone();
        let (rt, u, path) = {
            let mut s = state.lock();
            let u = &s.updater;
            if u.checking
                || u.downloading
                || u.installing
                || upgrade != u.completed
                || (upgrade && s.upgrade_blocker().is_some())
            {
                return;
            }
            let Some(path) = cached(&s.paths.cache_dir, u) else {
                return;
            };
            s.updater.installing = upgrade;
            s.updater.downloading = !upgrade;
            s.updater.status_text = if upgrade {
                "Checking installer before upgrade…"
            } else {
                "Downloading installer…"
            }
            .into();
            let msg = s.updater.status_text.clone();
            s.log_event("INFO", "updater", &msg);
            (s.tokio_rt.clone(), s.updater.clone(), path)
        };
        rt.spawn(async move {
            let result = if upgrade {
                if !verified(&path, &u).await {
                    Err("Cached installer changed. Download the update again.")
                } else if let Some(reason) = state.lock().upgrade_blocker() {
                    Err(reason)
                } else {
                    launch(&path)
                }
            } else {
                download(&state, &u, &path).await
            };
            if result.is_err() && !upgrade {
                let _ = fs::remove_file(path.with_extension("part")).await;
            }
            let mut s = state.lock();
            s.updater.downloading = false;
            s.updater.installing = false;
            match result {
                Ok(()) if upgrade => {
                    s.log_event("INFO", "updater", "Installer started. Closing application.");
                    let _ = s.ui_tx.send(UiEvent::QuitApp);
                }
                Ok(()) => {
                    ready(&mut s.updater);
                    s.log_event("INFO", "updater", "Installer verified and ready");
                }
                Err(err) => {
                    s.updater.completed = false;
                    s.updater.bytes_done = 0;
                    s.updater.status_text = err.into();
                    s.log_event("WARN", "updater", err);
                }
            }
            s.notify_ui();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[gpui::test]
    fn progress_and_upgrade_require_explicit_action(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let fixture = state.clone();
        state.lock().config.animations.enabled = false;
        let (app, view) = cx.add_window_view(move |_, cx| {
            let mut app = SpeechTranslateApp::new_headless(fixture, cx);
            app.active_page = crate::NavPage::About;
            app
        });
        let mut u = UpdaterState {
            update_available: true,
            latest_version: Some("3.0.0".into()),
            release_notes: "First change\nSecond change".into(),
            downloading: true,
            bytes_total: Some(3),
            digest: Some(hex::encode(Sha256::digest(b"abc"))),
            download_url: Some("https://example.invalid/".into()),
            ..Default::default()
        };
        let path = cached(&dir, &u).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        state.lock().updater = u.clone();
        app.update(view, |_, cx| cx.notify());
        view.refresh().unwrap();
        assert!(view.debug_bounds("download-update").is_some());
        let response = |bytes: &'static str| reqwest::Response::from(http::Response::new(bytes));
        let partial = path.with_extension("part");
        assert!(
            rt.block_on(receive(&state, &u, &path, response("bad")))
                .is_err()
        );
        assert!(!path.exists());
        rt.block_on(receive(&state, &u, &path, response("abc")))
            .unwrap();
        assert_eq!(state.lock().updater.bytes_done, 3);
        assert!(!partial.exists());
        ready(&mut u);
        {
            let mut s = state.lock();
            s.updater = u;
            s.batch_running = true;
            assert!(s.upgrade_blocker().is_some());
        }
        app.update(view, |_, cx| cx.notify());
        view.refresh().unwrap();
        let pos = view.debug_bounds("upgrade-now").unwrap().center();
        view.simulate_click(pos, Default::default());
        assert!(!state.lock().updater.installing);
        assert!(!state.lock().quitting);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn release_selection_and_installer_cache() {
        let digest = hex::encode(Sha256::digest(b"abc"));
        let releases = json!([
            {"tag_name":"v3.0.0","draft":true},
            {"tag_name":"v2.1.0-beta.1","draft":false},
            {"tag_name":"2.0.9","draft":false,"body":"## What's new in 2.0.9\n### Faster playback\n- Improved seeking\n<!-- end-highlights -->\n## Downloads"},
            {"tag_name":"v2.0.10","draft":false,"body":"Changes","assets":[
                {"name":SETUP,"state":"uploaded","size":3,"digest":format!("sha256:{digest}")}]}
        ]);
        let list = releases.as_array().unwrap();
        let version = Version::new(2, 0, 1);
        let u = select(list, &version, true);
        assert_eq!(u.latest_version.as_deref(), Some("2.0.10"));
        assert_eq!(u.release_notes, "Changes");
        assert_eq!(
            select(&list[2..3], &version, true).release_notes,
            "Faster playback\n- Improved seeking"
        );
        assert!(select(list, &version, false).download_url.is_none());
        assert!(!select(list, &Version::new(2, 0, 10), true).update_available);
        assert_eq!(
            select(&list[2..3], &version, true)
                .latest_version
                .as_deref(),
            Some("2.0.9")
        );
        assert_eq!(
            select(list, &Version::parse("2.0.0-alpha.1").unwrap(), true)
                .latest_version
                .as_deref(),
            Some("2.1.0-beta.1")
        );
        let tmp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = cached(&tmp, &u).unwrap();
        fs::create_dir_all(path.parent().unwrap()).await.unwrap();
        assert!(!verified(&path, &u).await);
        fs::write(&path, b"abc").await.unwrap();
        assert!(verified(&path, &u).await);
        fs::write(&path, b"bad").await.unwrap();
        assert!(!verified(&path, &u).await);
        fs::remove_dir_all(tmp).await.unwrap();
    }
}

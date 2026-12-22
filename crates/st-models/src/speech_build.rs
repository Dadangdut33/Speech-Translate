//! Optional local builds for engines requiring our offline model adapters.
//! The release workflow uses the same code as the in-app Build action.
use crate::runtimes::{
    RuntimeInstallEvent as Event, RuntimeInstallProgress, RuntimeMarker, install_speech_binary,
};
use st_core::RustEngine;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{process::Command, sync::mpsc::UnboundedSender};
use tokio_util::sync::CancellationToken;

struct WorkDir(PathBuf);
impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Build {
    engine: RustEngine,
    dir: WorkDir,
    cancel: CancellationToken,
    events: UnboundedSender<Event>,
}

impl Build {
    async fn step(&self, title: &str, program: &str, args: &[&str]) -> Result<(), String> {
        if self.cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        let _ = self.events.send(Event::Log(title.into()));
        let _ = self.events.send(Event::Progress(RuntimeInstallProgress {
            pack_id: self.engine.binary().into(),
            filename: title.into(),
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: 0,
            elapsed_secs: 0,
            eta_secs: None,
        }));
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(&self.dir.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("CMAKE_POLICY_VERSION_MINIMUM", "3.5")
            .env("CARGO_PROFILE_RELEASE_DEBUG", "0")
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let result = tokio::select! {
            _ = self.cancel.cancelled() => return Err("Cancelled".into()),
            out = command.output() => out.map_err(|e|format!("Cannot run {program}. Check your build tools. {e}"))?,
        };
        if !result.status.success() {
            let output = String::from_utf8_lossy(&result.stderr);
            let diagnostic = output
                .lines()
                .map(str::trim)
                .find(|l| {
                    l.contains("error C")
                        || l.contains("error LNK")
                        || l.contains("CMake Error")
                        || l.contains("fatal:")
                        || l.contains("ninja: error")
                        || l.starts_with("error[")
                })
                .or_else(|| output.lines().find(|l| l.starts_with("error:")))
                .or_else(|| output.lines().last())
                .unwrap_or("Check the build tools.");
            return Err(format!(
                "{title} failed. {}",
                diagnostic.chars().take(240).collect::<String>()
            ));
        }
        Ok(())
    }

    async fn checkout(&self, repo: &str, rev: &str, mode: &str) -> Result<(), String> {
        self.step("Preparing checkout", "git", &["init", "source"])
            .await?;
        self.step(
            "Downloading pinned sources",
            "git",
            &["-C", "source", "fetch", "--depth=1", repo, rev],
        )
        .await?;
        self.step(
            "Checking out sources",
            "git",
            &["-C", "source", "checkout", "--detach", rev],
        )
        .await?;
        self.write(
            "prepare.py",
            include_str!("../../../scripts/prepare_rust_asr.py"),
        )?;
        self.step(
            "Preparing local model adapter",
            if cfg!(windows) { "python" } else { "python3" },
            &["prepare.py", mode, "source"],
        )
        .await
    }

    fn write(&self, file: &str, data: &str) -> Result<(), String> {
        std::fs::write(self.dir.0.join(file), data).map_err(|e| e.to_string())
    }

    async fn compile(&self) -> Result<PathBuf, String> {
        use RustEngine::*;
        let mut args = vec![
            "build",
            "--release",
            "--target-dir",
            "out",
            "--manifest-path",
        ];
        match self.engine {
            QwenCandle => {
                std::fs::create_dir(self.dir.0.join("src")).map_err(|e| e.to_string())?;
                self.write(
                    "Cargo.toml",
                    include_str!("../../../runtimes/qwen3-asr/Cargo.toml"),
                )?;
                self.write(
                    "Cargo.lock",
                    include_str!("../../../runtimes/qwen3-asr/Cargo.lock"),
                )?;
                self.write(
                    "src/main.rs",
                    include_str!("../../../runtimes/qwen3-asr/src/main.rs"),
                )?;
                args.extend(["Cargo.toml", "--locked"]);
            }
            CandleWhisper => {
                self.checkout(
                    "https://github.com/huggingface/candle.git",
                    "e3e84bdddd7166561f862054a54a82fa49bde1b8",
                    "whisper",
                )
                .await?;
                args.extend([
                    "source/candle-examples/Cargo.toml",
                    "--example",
                    "st-candle-whisper",
                    "--features",
                    "symphonia",
                ]);
            }
            Kyutai => {
                self.checkout(
                    "https://github.com/kyutai-labs/delayed-streams-modeling.git",
                    "4c4f65e147df056adf3346290d64c7b9649b18c9",
                    "kyutai",
                )
                .await?;
                args.extend(["source/stt-rs/Cargo.toml", "--bin", "st-kyutai"]);
            }
            _ => return Err("This runtime uses upstream releases.".into()),
        }
        self.step("Compiling CPU runtime and dependencies", "cargo", &args)
            .await?;
        let mut path = self.dir.0.join("out/release");
        if self.engine == CandleWhisper {
            path.push("examples");
        }
        Ok(path.join(super::rust_asr::binary_name(self.engine)))
    }
}

pub async fn build_and_install(
    engine: RustEngine,
    root: &Path,
    cancel: CancellationToken,
    events: UnboundedSender<Event>,
) -> Result<RuntimeMarker, String> {
    // CMake and native build tools can still impose Windows path limits.
    let path = std::env::temp_dir().join(format!(
        "st-{:012x}",
        uuid::Uuid::new_v4().as_u128() & 0xffffffffffff
    ));
    std::fs::create_dir(&path).map_err(|e| e.to_string())?;
    let build = Build {
        engine,
        dir: WorkDir(path),
        cancel,
        events,
    };
    let src = build.compile().await?;
    if build.cancel.is_cancelled() {
        return Err("Cancelled".into());
    }
    let marker = install_speech_binary(engine, root, &src, "CPU build", "local")?;
    if matches!(engine, RustEngine::CandleWhisper | RustEngine::Kyutai) {
        let dest = crate::pack_dir(root, crate::RuntimePackId::Speech(engine));
        for license in ["LICENSE-MIT", "LICENSE-APACHE"] {
            std::fs::copy(build.dir.0.join("source").join(license), dest.join(license))
                .map_err(|e| e.to_string())?;
        }
    }
    let _ = build.events.send(Event::Completed(marker.clone()));
    Ok(marker)
}

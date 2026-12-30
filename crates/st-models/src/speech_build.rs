use crate::runtimes::{
    RuntimeInstallEvent as Event, RuntimeInstallProgress, RuntimeMarker, RuntimePackId,
};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{process::Command, sync::mpsc::UnboundedSender};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildDevice {
    Cpu,
    Cuda,
    Metal,
    Vulkan,
}
impl BuildDevice {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Cuda => "CUDA",
            Self::Metal => "Metal",
            Self::Vulkan => "Vulkan",
        }
    }
    pub fn options(pack: RuntimePackId, has_nvidia: bool) -> Vec<Self> {
        Self::options_for(
            pack,
            std::env::consts::OS,
            std::env::consts::ARCH,
            has_nvidia,
        )
    }
    fn options_for(pack: RuntimePackId, os: &str, arch: &str, nvidia: bool) -> Vec<Self> {
        let cuda = matches!(os, "windows" | "linux") && arch == "x86_64" && nvidia;
        let metal = os == "macos" && arch == "aarch64";
        match pack {
            RuntimePackId::WhisperCpu => vec![Self::Cpu],
            RuntimePackId::WhisperVulkan if matches!(os, "windows" | "linux") => vec![Self::Vulkan],
            RuntimePackId::WhisperMetal if metal => vec![Self::Metal],
            RuntimePackId::WhisperCuda if cuda => vec![Self::Cuda],
            _ => vec![],
        }
    }
}

struct WorkDir(PathBuf);
impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Build {
    pack: RuntimePackId,
    device: BuildDevice,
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
            pack_id: self.pack.as_str().into(),
            filename: title.into(),
            phase: crate::RuntimeInstallPhase::Preparing,
            processed_bytes: 0,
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
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            command.creation_flags(0x08000000);
        }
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

    async fn checkout(&self, repo: &str, rev: &str) -> Result<(), String> {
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
        .await
    }

    async fn prerequisites(&self) -> Result<(), String> {
        if !BuildDevice::options(self.pack, true).contains(&self.device) {
            return Err("Unsupported runtime and device combination on this platform.".into());
        }
        self.step("Checking CMake", "cmake", &["--version"]).await?;
        match self.device {
            BuildDevice::Cuda => {
                self.step("Checking NVIDIA driver", "nvidia-smi", &["-L"])
                    .await?;
                self.step("Checking CUDA Toolkit", "nvcc", &["--version"])
                    .await?;
            }
            BuildDevice::Metal => {
                self.step("Checking Metal compiler", "xcrun", &["--find", "metal"])
                    .await?
            }
            BuildDevice::Vulkan => {
                self.step("Checking Vulkan SDK", "glslc", &["--version"])
                    .await?
            }
            BuildDevice::Cpu => {}
        }
        Ok(())
    }

    async fn whisper_cpp(&self) -> Result<PathBuf, String> {
        self.checkout(
            "https://github.com/ggml-org/whisper.cpp.git",
            "96ec4d9823e9d0211944172da35f9f29134af990",
        )
        .await?;
        let mut args = vec![
            "-S",
            "source",
            "-B",
            "out",
            "-DCMAKE_BUILD_TYPE=Release",
            "-DBUILD_SHARED_LIBS=OFF",
            "-DWHISPER_BUILD_TESTS=OFF",
            "-DWHISPER_BUILD_EXAMPLES=ON",
            "-DWHISPER_BUILD_SERVER=ON",
        ];
        args.push(match self.device {
            BuildDevice::Metal => "-DGGML_METAL=ON",
            BuildDevice::Vulkan => "-DGGML_VULKAN=ON",
            BuildDevice::Cuda => "-DGGML_CUDA=ON",
            BuildDevice::Cpu => "-DGGML_METAL=OFF",
        });
        self.step("Configuring whisper.cpp v1.9.6", "cmake", &args)
            .await?;
        self.step(
            "Building whisper-cli and whisper-server",
            "cmake",
            &[
                "--build",
                "out",
                "--config",
                "Release",
                "--target",
                "whisper-cli",
                "whisper-server",
                "--parallel",
                "4",
            ],
        )
        .await?;
        let bin = self.dir.0.join("out/bin");
        Ok(if bin.join("Release").is_dir() {
            bin.join("Release")
        } else {
            bin
        })
    }
}

pub async fn build_and_install(
    pack: RuntimePackId,
    device: BuildDevice,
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
        pack,
        device,
        dir: WorkDir(path),
        cancel,
        events,
    };
    build.prerequisites().await?;
    let bin = build.whisper_cpp().await?;
    if build.cancel.is_cancelled() {
        return Err("Cancelled".into());
    }
    let marker = crate::runtimes::install_folder(
        pack,
        root,
        &bin,
        "v1.9.6 · local",
        pack.release_page_url(),
    )?;
    let _ = build.events.send(Event::Completed(marker.clone()));
    Ok(marker)
}

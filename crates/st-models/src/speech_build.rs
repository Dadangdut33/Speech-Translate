//! Optional local builds for engines requiring our offline model adapters.
//! CI exercises the CPU build on all three operating systems without publishing binaries.
use crate::runtimes::{
    RuntimeInstallEvent as Event, RuntimeInstallProgress, RuntimeMarker, RuntimePackId,
    install_speech_binary,
};
#[path = "speech_adapter.rs"]
mod speech_adapter;
use st_core::RustEngine;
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
            RuntimePackId::Speech(e) if e.has_source_build() => {
                let mut choices = vec![Self::Cpu];
                if cuda {
                    choices.push(Self::Cuda);
                }
                if metal && e != RustEngine::CandleVoxtral {
                    choices.push(Self::Metal);
                }
                choices
            }
            RuntimePackId::WhisperCpu => vec![Self::Cpu],
            RuntimePackId::WhisperVulkan if matches!(os, "windows" | "linux") => vec![Self::Vulkan],
            RuntimePackId::WhisperMetal if metal => vec![Self::Metal],
            RuntimePackId::WhisperCuda if cuda => vec![Self::Cuda],
            _ => vec![],
        }
    }
    fn features(self, engine: RustEngine) -> &'static str {
        match (engine, self) {
            (RustEngine::CandleVoxtral, Self::Cuda) => "tekken,symphonia,rubato,cuda",
            (RustEngine::CandleVoxtral, _) => "tekken,symphonia,rubato",
            (RustEngine::CandleWhisper, Self::Metal) => "symphonia,metal",
            (RustEngine::CandleWhisper, Self::Cuda) => "symphonia,cuda",
            (RustEngine::CandleWhisper, _) => "symphonia",
            (_, Self::Metal) => "metal",
            (_, Self::Cuda) => "cuda",
            _ => "",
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
        {
            command.creation_flags(0x08000000);
            // Kyutai pins a cmake-rs release that predates the VS 2026
            // generator. Use the active developer shell's Ninja if available.
            if program == "cargo"
                && self.pack == RuntimePackId::Speech(RustEngine::Kyutai)
                && std::env::var_os("CMAKE_GENERATOR").is_none()
                && std::env::var_os("VCToolsInstallDir").is_some()
                && std::env::var_os("PATH").is_some_and(|path| {
                    std::env::split_paths(&path).any(|dir| dir.join("ninja.exe").is_file())
                })
            {
                command.env("CMAKE_GENERATOR", "Ninja");
            }
        }
        let result = tokio::select! {
            _ = self.cancel.cancelled() => return Err("Cancelled".into()),
            out = command.output() => out.map_err(|e|format!("Cannot run {program}. Check your build tools. {e}"))?,
        };
        if !result.status.success() {
            let output = String::from_utf8_lossy(&result.stderr);
            if output.contains("couldn't determine visual studio generator") {
                return Err("Launch Speech Translate from an x64 Visual Studio developer shell with CMake and Ninja installed, then rebuild Kyutai.".into());
            }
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
        if mode == "whisper.cpp" {
            return Ok(());
        }
        speech_adapter::prepare(&self.dir.0.join("source"), mode)
            .map_err(|e| format!("Cannot prepare the offline runtime. {e}"))
    }

    fn write(&self, file: &str, data: &str) -> Result<(), String> {
        std::fs::write(self.dir.0.join(file), data).map_err(|e| e.to_string())
    }

    async fn prerequisites(&self) -> Result<(), String> {
        if !BuildDevice::options(self.pack, true).contains(&self.device) {
            return Err("Unsupported runtime and device combination on this platform.".into());
        }
        if self.pack == RuntimePackId::Speech(RustEngine::Kyutai) {
            self.step("Checking CMake", "cmake", &["--version"]).await?;
        }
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
            "whisper.cpp",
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

    async fn compile(&self, engine: RustEngine) -> Result<PathBuf, String> {
        use RustEngine::*;
        let mut args = vec![
            "build",
            "--release",
            "--target-dir",
            "out",
            "--manifest-path",
        ];
        match engine {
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
            CandleWhisper | CandleVoxtral => {
                self.checkout(
                    "https://github.com/huggingface/candle.git",
                    "e3e84bdddd7166561f862054a54a82fa49bde1b8",
                    if engine == CandleWhisper {
                        "whisper"
                    } else {
                        "voxtral"
                    },
                )
                .await?;
                args.extend([
                    "source/candle-examples/Cargo.toml",
                    "--example",
                    engine.binary(),
                ]);
            }
            Kyutai => {
                self.checkout(
                    "https://github.com/kyutai-labs/delayed-streams-modeling.git",
                    "4c4f65e147df056adf3346290d64c7b9649b18c9",
                    "kyutai",
                )
                .await?;
                args.extend(["source/stt-rs/Cargo.toml", "--bin", "st-kyutai", "--locked"]);
            }
            _ => return Err("This runtime uses upstream releases.".into()),
        }
        let features = self.device.features(engine);
        if !features.is_empty() {
            args.extend(["--features", features]);
        }
        self.step(
            &format!("Compiling {} runtime and dependencies", self.device.label()),
            "cargo",
            &args,
        )
        .await?;
        let mut path = self.dir.0.join("out/release");
        if matches!(engine, CandleWhisper | CandleVoxtral) {
            path.push("examples");
        }
        Ok(path.join(super::rust_asr::binary_name(engine)))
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
    let RuntimePackId::Speech(engine) = pack else {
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
        return Ok(marker);
    };
    let src = build.compile(engine).await?;
    if build.cancel.is_cancelled() {
        return Err("Cancelled".into());
    }
    let marker = install_speech_binary(
        engine,
        root,
        &src,
        &format!("{} build", device.label()),
        "local",
    )?;
    if matches!(
        engine,
        RustEngine::CandleWhisper | RustEngine::CandleVoxtral | RustEngine::Kyutai
    ) {
        let dest = crate::pack_dir(root, crate::RuntimePackId::Speech(engine));
        for license in ["LICENSE-MIT", "LICENSE-APACHE"] {
            std::fs::copy(build.dir.0.join("source").join(license), dest.join(license))
                .map_err(|e| e.to_string())?;
        }
    }
    let _ = build.events.send(Event::Completed(marker.clone()));
    Ok(marker)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adapter_build_matrix() {
        use BuildDevice::*;
        for engine in [
            RustEngine::QwenCandle,
            RustEngine::Kyutai,
            RustEngine::CandleWhisper,
        ] {
            let pack = RuntimePackId::Speech(engine);
            for os in ["windows", "linux"] {
                assert_eq!(BuildDevice::options_for(pack, os, "x86_64", false), [Cpu]);
                assert_eq!(
                    BuildDevice::options_for(pack, os, "x86_64", true),
                    [Cpu, Cuda]
                );
            }
            assert_eq!(
                BuildDevice::options_for(pack, "macos", "aarch64", false),
                [Cpu, Metal]
            );
            assert_eq!(
                BuildDevice::options_for(pack, "macos", "x86_64", false),
                [Cpu]
            );
        }
        let voxtral = RuntimePackId::Speech(RustEngine::CandleVoxtral);
        assert_eq!(
            BuildDevice::options_for(voxtral, "macos", "aarch64", false),
            [Cpu]
        );
        assert_eq!(
            BuildDevice::options_for(voxtral, "linux", "x86_64", true),
            [Cpu, Cuda]
        );
        assert_eq!(Cuda.features(RustEngine::CandleWhisper), "symphonia,cuda");
        assert_eq!(Metal.features(RustEngine::Kyutai), "metal");
        assert!(
            BuildDevice::options_for(
                RuntimePackId::Speech(RustEngine::Trit),
                "linux",
                "x86_64",
                true
            )
            .is_empty()
        );
    }
}

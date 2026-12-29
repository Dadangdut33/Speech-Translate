use super::types::*;
use st_core::RuntimeResolutionMode;
use std::path::{Path, PathBuf};

pub fn pack_dir(runtimes_dir: &Path, pack_id: RuntimePackId) -> PathBuf {
    runtimes_dir.join(pack_id.subdir())
}

pub(super) fn read_marker(dir: &Path) -> Option<RuntimeMarker> {
    let raw = std::fs::read_to_string(dir.join(RUNTIME_MARKER_FILE)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub(super) fn write_marker(dir: &Path, marker: &RuntimeMarker) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| {
        format!(
            "Failed to create runtime directory '{}': {e}",
            dir.display()
        )
    })?;
    let json = serde_json::to_string_pretty(marker)
        .map_err(|e| format!("Failed to serialize runtime marker: {e}"))?;
    std::fs::write(dir.join(RUNTIME_MARKER_FILE), json)
        .map_err(|e| format!("Failed to write {}: {e}", RUNTIME_MARKER_FILE))
}

// Official x86-64 Pocket TTS builds target x86-64-v3.
pub(super) fn pocket_cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("fma")
            && std::is_x86_feature_detected!("bmi1")
            && std::is_x86_feature_detected!("bmi2")
            && std::is_x86_feature_detected!("f16c")
            && std::is_x86_feature_detected!("lzcnt")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        cfg!(target_arch = "aarch64")
    }
}

fn is_whisper_cli_filename(name: &str) -> bool {
    let n = name.to_lowercase();
    #[cfg(target_os = "windows")]
    {
        matches!(n.as_str(), "whisper-cli.exe" | "main.exe" | "whisper.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        matches!(n.as_str(), "whisper-cli" | "whisper")
    }
}

fn is_onnx_dylib_filename(name: &str) -> bool {
    let n = name.to_lowercase();
    #[cfg(target_os = "windows")]
    {
        n == "onnxruntime.dll"
    }
    #[cfg(target_os = "macos")]
    {
        n == "libonnxruntime.dylib" || (n.starts_with("libonnxruntime.") && n.ends_with(".dylib"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        n == "libonnxruntime.so" || n.starts_with("libonnxruntime.so.")
    }
}

pub(super) fn is_primary_file_for_pack(pack_id: RuntimePackId, filename: &str) -> bool {
    if let RuntimePackId::Speech(engine) = pack_id {
        return filename == crate::rust_asr::binary_name(engine);
    }
    match pack_id.backend() {
        "pocket-tts" => {
            filename
                == if cfg!(windows) {
                    "pocket-tts.exe"
                } else {
                    "pocket-tts"
                }
        }
        "whisper" => is_whisper_cli_filename(filename),
        "sherpa" => {
            filename
                == if cfg!(windows) {
                    "sherpa-onnx-offline.exe"
                } else {
                    "sherpa-onnx-offline"
                }
        }
        "espeak" => {
            let n = filename.to_lowercase();
            #[cfg(windows)]
            {
                n == "espeak-ng.exe"
            }
            #[cfg(not(windows))]
            {
                n == "espeak-ng"
            }
        }
        _ => is_onnx_dylib_filename(filename),
    }
}

/// Recursively walks up to `max_depth` levels looking for a matching primary binary/library.
pub(super) fn find_primary_file_in_dir(
    dir: &Path,
    pack_id: RuntimePackId,
    max_depth: usize,
) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    let mut fallback: Option<PathBuf> = None;
    while let Some((cur, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if is_primary_file_for_pack(pack_id, name) {
                        // Prefer exact canonical name (`whisper-cli` or `onnxruntime.dll`).
                        let lower = name.to_lowercase();
                        if lower.starts_with("whisper-cli")
                            || lower == "onnxruntime.dll"
                            || lower == "libonnxruntime.so"
                            || lower == "libonnxruntime.dylib"
                            || lower == "espeak-ng.exe"
                            || lower == "espeak-ng"
                        {
                            return Some(path);
                        }
                        if fallback.is_none() {
                            fallback = Some(path);
                        }
                    }
                }
            } else if path.is_dir() && depth < max_depth {
                stack.push((path, depth + 1));
            }
        }
    }
    fallback
}

/// Collects relative paths for marker verification (capped so huge CUDA dirs stay snappy).
pub(super) fn collect_relative_files(root: &Path, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if fname == RUNTIME_MARKER_FILE {
                    continue;
                }
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                    if out.len() >= limit {
                        return out;
                    }
                }
            } else if p.is_dir() {
                stack.push(p);
            }
        }
    }
    out.sort();
    out
}

pub fn dir_total_size_bytes(dir: &Path) -> u64 {
    if !dir.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
            } else if p.is_dir() {
                stack.push(p);
            }
        }
    }
    total
}

fn find_in_system_path(pack_id: RuntimePackId) -> Option<PathBuf> {
    if let RuntimePackId::Speech(engine) = pack_id {
        return crate::rust_asr::locate(engine, Path::new(""), RuntimeResolutionMode::System);
    }
    // A generic executable on PATH cannot establish which GPU providers it includes.
    if pack_id.backend() == "sherpa" && pack_id != RuntimePackId::SherpaCpu {
        return None;
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        if let Some(found) = find_primary_file_in_dir(&dir, pack_id, 0) {
            return Some(found);
        }
    }
    #[cfg(windows)]
    if pack_id == RuntimePackId::EspeakNg {
        for extra in [
            r"C:\Program Files\eSpeak NG",
            r"C:\Program Files (x86)\eSpeak NG",
        ] {
            if let Some(found) = find_primary_file_in_dir(Path::new(extra), pack_id, 0) {
                return Some(found);
            }
        }
    }
    #[cfg(unix)]
    {
        for extra in [
            "/usr/local/lib",
            "/usr/lib",
            "/opt/homebrew/lib",
            "/usr/local/bin",
            "/opt/homebrew/bin",
        ] {
            if let Some(found) = find_primary_file_in_dir(Path::new(extra), pack_id, 0) {
                return Some(found);
            }
        }
    }
    None
}

fn inspect_single_pack(
    runtimes_dir: &Path,
    pack_id: RuntimePackId,
    mode: RuntimeResolutionMode,
    embedded_whisper: bool,
    embedded_onnx: bool,
) -> RuntimePackInfo {
    let target_dir = pack_dir(runtimes_dir, pack_id);
    let embedded = match pack_id.backend() {
        "whisper" => embedded_whisper,
        "onnx" => embedded_onnx,
        _ => false,
    };

    let check_app = matches!(
        mode,
        RuntimeResolutionMode::AppOnly | RuntimeResolutionMode::Auto
    );
    let check_system = matches!(
        mode,
        RuntimeResolutionMode::System | RuntimeResolutionMode::Auto
    );

    let mut installed_source = None;
    let state = if embedded {
        RuntimePackState::Embedded
    } else if check_app {
        if let Some(marker) = read_marker(&target_dir) {
            let primary_path = target_dir.join(&marker.primary_file);
            let missing_cuda = if pack_id == RuntimePackId::OnnxGpu
                && primary_path.is_file()
                && super::onnx_cuda::managed(&marker)
            {
                super::onnx_cuda::missing(&primary_path)
            } else {
                None
            };
            if let Some(file) = missing_cuda {
                RuntimePackState::MissingFiles {
                    dir: target_dir.display().to_string(),
                    reason: format!(
                        "Missing {file}. Repair ONNX Runtime (GPU) to install CUDA and cuDNN."
                    ),
                }
            } else if primary_path.is_file() {
                installed_source = Some(marker.source_url);
                let bytes = if marker.size_bytes > 0 {
                    marker.size_bytes
                } else {
                    dir_total_size_bytes(&target_dir)
                };
                RuntimePackState::Installed {
                    version: marker.version,
                    path: target_dir.display().to_string(),
                    primary_file: primary_path.display().to_string(),
                    size_bytes: bytes,
                    marker_verified: true,
                }
            } else {
                RuntimePackState::MissingFiles {
                    dir: target_dir.display().to_string(),
                    reason: format!("Marker present, but '{}' is missing.", marker.primary_file),
                }
            }
        } else if let Some(primary) = find_primary_file_in_dir(&target_dir, pack_id, 3) {
            let bytes = dir_total_size_bytes(&target_dir);
            RuntimePackState::Installed {
                version: "untracked".into(),
                path: target_dir.display().to_string(),
                primary_file: primary.display().to_string(),
                size_bytes: bytes,
                marker_verified: false,
            }
        } else if check_system {
            if let Some(sys_path) = find_in_system_path(pack_id) {
                RuntimePackState::SystemDetected {
                    version: "system".into(),
                    path: sys_path.display().to_string(),
                }
            } else {
                RuntimePackState::NotInstalled
            }
        } else {
            RuntimePackState::NotInstalled
        }
    } else if check_system {
        if let Some(sys_path) = find_in_system_path(pack_id) {
            RuntimePackState::SystemDetected {
                version: "system".into(),
                path: sys_path.display().to_string(),
            }
        } else {
            RuntimePackState::NotInstalled
        }
    } else {
        RuntimePackState::NotInstalled
    };

    let (installed, version, size_bytes, primary_file, disp_path) = match &state {
        RuntimePackState::Installed {
            version,
            path,
            primary_file,
            size_bytes,
            ..
        } => (
            true,
            Some(version.clone()),
            *size_bytes,
            Some(primary_file.clone()),
            path.clone(),
        ),
        RuntimePackState::SystemDetected { version, path } => (
            true,
            Some(version.clone()),
            0,
            Some(path.clone()),
            path.clone(),
        ),
        RuntimePackState::Embedded => (
            true,
            Some("embedded".into()),
            0,
            None,
            target_dir.display().to_string(),
        ),
        RuntimePackState::MissingFiles { dir, .. } => (false, None, 0, None, dir.clone()),
        RuntimePackState::NotInstalled => (false, None, 0, None, target_dir.display().to_string()),
    };

    RuntimePackInfo {
        id: pack_id.as_str().into(),
        name: pack_id.display_name().into(),
        backend: pack_id.backend().into(),
        device_label: pack_id.device_label().into(),
        subdir: pack_id.subdir().into(),
        approx_size_mb: pack_id.approx_size_mb(),
        installed,
        ready: state.is_ready(),
        version,
        size_bytes,
        path: disp_path,
        primary_file,
        installed_source,
        source_page_url: pack_id.release_page_url().into(),
        description: pack_id.description().into(),
        has_official_prebuilt: pack_id.has_official_prebuilt(),
        state,
    }
}

/// Inspects all managed runtime packs with full awareness of resolution mode and embedded Cargo features.
pub fn inspect_runtime_packs_full(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    embedded_whisper: bool,
    embedded_onnx: bool,
) -> Vec<RuntimePackInfo> {
    RuntimePackId::all()
        .iter()
        .map(|&id| inspect_single_pack(runtimes_dir, id, mode, embedded_whisper, embedded_onnx))
        .collect()
}

pub fn inspect_runtime_packs_with_mode(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
) -> Vec<RuntimePackInfo> {
    inspect_runtime_packs_full(runtimes_dir, mode, false, false)
}

/// Default inspection helper (`AppOnly`, no embedded assumptions).
pub fn inspect_runtime_packs(runtimes_dir: &Path) -> Vec<RuntimePackInfo> {
    inspect_runtime_packs_with_mode(runtimes_dir, RuntimeResolutionMode::AppOnly)
}

/// Verifies a single pack on disk and returns its fresh status record.
pub fn verify_runtime_pack(
    pack_id: RuntimePackId,
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    embedded_whisper: bool,
    embedded_onnx: bool,
) -> RuntimePackInfo {
    inspect_single_pack(runtimes_dir, pack_id, mode, embedded_whisper, embedded_onnx)
}

/// Locates the best installed `whisper-cli` executable respecting `mode` and GPU preference.
/// Also checks legacy `{runtimes_dir}/whisper/` for manually dropped binaries.
pub fn find_managed_whisper_cli(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    prefer_gpu: bool,
) -> Option<(PathBuf, String)> {
    let order = if prefer_gpu {
        [
            RuntimePackId::WhisperMetal,
            RuntimePackId::WhisperCuda,
            RuntimePackId::WhisperVulkan,
            RuntimePackId::WhisperCpu,
        ]
    } else {
        [
            RuntimePackId::WhisperCpu,
            RuntimePackId::WhisperMetal,
            RuntimePackId::WhisperVulkan,
            RuntimePackId::WhisperCuda,
        ]
    };

    if matches!(
        mode,
        RuntimeResolutionMode::AppOnly | RuntimeResolutionMode::Auto
    ) {
        for pid in order {
            let dir = pack_dir(runtimes_dir, pid);
            if let Some(marker) = read_marker(&dir) {
                let p = dir.join(&marker.primary_file);
                if p.is_file() {
                    return Some((p, pid.device_label().into()));
                }
            } else if let Some(p) = find_primary_file_in_dir(&dir, pid, 3) {
                return Some((p, pid.device_label().into()));
            }
        }
        // Legacy flat folder fallback: `{runtimes_dir}/whisper/`
        if let Some(p) =
            find_primary_file_in_dir(&runtimes_dir.join("whisper"), RuntimePackId::WhisperCpu, 1)
        {
            return Some((p, "Local".into()));
        }
    }

    if matches!(
        mode,
        RuntimeResolutionMode::Auto | RuntimeResolutionMode::System
    ) {
        if let Some(p) = find_in_system_path(RuntimePackId::WhisperCpu) {
            return Some((p, "System".into()));
        }
    }

    None
}

/// Locates `whisper-server` right beside the resolved `whisper-cli` executable (or on PATH).
/// Keeping `whisper-server` warm eliminates multi-second model/CUDA cold-start delays per utterance.
pub fn find_managed_whisper_server(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    prefer_gpu: bool,
) -> Option<(PathBuf, String)> {
    let exe_name = if cfg!(target_os = "windows") {
        "whisper-server.exe"
    } else {
        "whisper-server"
    };
    if let Some((cli_path, dev_label)) = find_managed_whisper_cli(runtimes_dir, mode, prefer_gpu) {
        if let Some(parent) = cli_path.parent() {
            let sibling = parent.join(exe_name);
            if sibling.is_file() {
                return Some((sibling, dev_label));
            }
        }
    }
    if matches!(
        mode,
        RuntimeResolutionMode::Auto | RuntimeResolutionMode::System
    ) {
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(exe_name);
                if candidate.is_file() {
                    return Some((candidate, "System".into()));
                }
            }
        }
    }
    None
}

/// Locates the best installed `onnxruntime` dynamic library respecting `mode` and GPU preference.
pub fn find_managed_onnx_dylib(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    prefer_gpu: bool,
) -> Option<(PathBuf, String)> {
    // ort loads a single DLL for the process. A managed GPU build also supports CPU
    // sessions, so prefer it even when the first user is a CPU speech helper.
    let shared_gpu = !prefer_gpu
        && mode != RuntimeResolutionMode::System
        && read_marker(&pack_dir(runtimes_dir, RuntimePackId::OnnxGpu)).is_some_and(|marker| {
            let primary = pack_dir(runtimes_dir, RuntimePackId::OnnxGpu).join(marker.primary_file);
            primary.is_file() && super::onnx_cuda::missing(&primary).is_none()
        });
    let order = if prefer_gpu || shared_gpu {
        [RuntimePackId::OnnxGpu, RuntimePackId::OnnxCpu]
    } else {
        [RuntimePackId::OnnxCpu, RuntimePackId::OnnxGpu]
    };

    if matches!(
        mode,
        RuntimeResolutionMode::AppOnly | RuntimeResolutionMode::Auto
    ) {
        for pid in order {
            let dir = pack_dir(runtimes_dir, pid);
            if let Some(marker) = read_marker(&dir) {
                let p = dir.join(&marker.primary_file);
                if p.is_file() {
                    return Some((p, pid.device_label().into()));
                }
            } else if let Some(p) = find_primary_file_in_dir(&dir, pid, 3) {
                return Some((p, pid.device_label().into()));
            }
        }
        // Legacy flat folder fallback: `{runtimes_dir}/onnx/`
        if let Some(p) =
            find_primary_file_in_dir(&runtimes_dir.join("onnx"), RuntimePackId::OnnxCpu, 2)
        {
            return Some((p, "Local".into()));
        }
    }

    if matches!(
        mode,
        RuntimeResolutionMode::Auto | RuntimeResolutionMode::System
    ) {
        if let Some(p) = find_in_system_path(RuntimePackId::OnnxCpu) {
            return Some((p, "System".into()));
        }
    }

    None
}

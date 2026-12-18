use serde::{Deserialize, Serialize};
use st_core::PerformancePolicy;
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum WorkerRole {
    Asr,
    Translation,
    Tts,
}

impl WorkerRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Asr => "asr",
            Self::Translation => "translation",
            Self::Tts => "tts",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Asr => "ASR Worker",
            Self::Translation => "Translation Worker",
            Self::Tts => "TTS Worker",
        }
    }
}

/// Optional on-demand native runtime pack living under `{base_dir}/runtimes/{subdir}/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimePackInfo {
    pub id: String,
    pub name: String,
    pub subdir: String,
    pub approx_size_mb: u32,
    pub installed: bool,
    pub path: String,
    pub description: String,
}

pub fn inspect_runtime_packs(runtimes_dir: &Path) -> Vec<RuntimePackInfo> {
    let whisper_dir = runtimes_dir.join("whisper");
    let onnx_dir = runtimes_dir.join("onnx");

    let has_any_lib = |dir: &Path| -> bool {
        std::fs::read_dir(dir)
            .ok()
            .map(|rd| {
                rd.flatten().any(|e| {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    n.ends_with(".dll") || n.ends_with(".so") || n.ends_with(".dylib")
                })
            })
            .unwrap_or(false)
    };

    vec![
        RuntimePackInfo {
            id: "whisper-vulkan-builtin".into(),
            name: "whisper.cpp (CPU + Vulkan Built-in)".into(),
            subdir: "whisper".into(),
            approx_size_mb: 5,
            installed: true,
            path: whisper_dir.display().to_string(),
            description: "Built-in lightweight GGML engine supporting CPU and cross-vendor Vulkan GPU acceleration.".into(),
        },
        RuntimePackInfo {
            id: "whisper-cuda-pack".into(),
            name: "whisper.cpp CUDA Acceleration Pack".into(),
            subdir: "whisper".into(),
            approx_size_mb: 180,
            installed: has_any_lib(&whisper_dir),
            path: whisper_dir.display().to_string(),
            description: "Optional NVIDIA CUDA shared libraries (cuBLAS / cudart) for maximum RTX throughput.".into(),
        },
        RuntimePackInfo {
            id: "onnxruntime-pack".into(),
            name: "ONNX Runtime (Parakeet / SenseVoice / Kokoro / Pyannote)".into(),
            subdir: "onnx".into(),
            approx_size_mb: 210,
            installed: has_any_lib(&onnx_dir),
            path: onnx_dir.display().to_string(),
            description: "Shared ONNX Runtime libraries for multi-model ASR, VAD, forced alignment, diarization, and neural TTS.".into(),
        },
    ]
}

#[derive(Debug, Clone, Copy)]
pub struct MemorySample {
    pub app_ram_mb: f32,
    pub workers_ram_mb: f32,
}

#[derive(Debug, Clone)]
pub struct ActiveWorkerSnapshot {
    pub role: WorkerRole,
    pub label: String,
    pub pid: u32,
    pub ram_mb: f32,
    pub cpu_pct: f32,
    pub uptime_secs: u64,
    pub idle_secs: u64,
    pub auto_unload_remaining_secs: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct PerformanceSnapshot {
    pub app_pid: u32,
    pub app_ram_mb: f32,
    pub app_cpu_pct: f32,
    pub app_uptime_secs: u64,
    pub workers: Vec<ActiveWorkerSnapshot>,
    pub total_workers_ram_mb: f32,
    pub history: Vec<MemorySample>,
    pub paused: bool,
}

struct ManagedWorker {
    label: String,
    child: Child,
    started_at: Instant,
    last_used: Instant,
}

/// Manages isolated `st-worker` child processes, live per-process RAM/CPU telemetry,
/// rolling memory chart samples, idle auto-unload enforcement, and OS working-set trimming.
pub struct WorkerManager {
    sys: System,
    app_pid: u32,
    app_started_at: Instant,
    workers: BTreeMap<WorkerRole, ManagedWorker>,
    history: VecDeque<MemorySample>,
    pub paused: bool,
}

impl Default for WorkerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkerManager {
    pub fn new() -> Self {
        let app_pid = std::process::id();
        let mut sys = System::new().expect("sysinfo System::new");
        sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(app_pid)]), true);
        let mut mgr = Self {
            sys,
            app_pid,
            app_started_at: Instant::now(),
            workers: BTreeMap::new(),
            history: VecDeque::with_capacity(90),
            paused: false,
        };
        // Seed initial sample so the live chart renders smoothly immediately.
        let snap = mgr.sample_now(&PerformancePolicy::default());
        mgr.history.push_back(MemorySample {
            app_ram_mb: snap.app_ram_mb,
            workers_ram_mb: snap.total_workers_ram_mb,
        });
        mgr
    }

    /// Finds the sibling `st-worker` executable next to the current running binary.
    fn worker_binary_path() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        #[cfg(target_os = "windows")]
        let name = "st-worker.exe";
        #[cfg(not(target_os = "windows"))]
        let name = "st-worker";
        let candidate = dir.join(name);
        if candidate.exists() {
            Some(candidate)
        } else {
            None
        }
    }

    /// Ensures a dedicated `st-worker` process is running for `role`, or refreshes its idle timer.
    pub fn ensure_worker(
        &mut self,
        role: WorkerRole,
        label: impl Into<String>,
        runtime_dir: &Path,
        model_id: &str,
    ) -> Result<u32, String> {
        let label_str = label.into();
        if let Some(existing) = self.workers.get_mut(&role) {
            if existing.child.try_wait().ok().flatten().is_none() {
                existing.last_used = Instant::now();
                existing.label = label_str;
                return Ok(existing.child.id());
            }
        }
        let bin = Self::worker_binary_path()
            .ok_or_else(|| "st-worker executable not found next to speech-translate binary".to_string())?;
        let mut cmd = Command::new(bin);
        cmd.arg("--role")
            .arg(role.as_str())
            .arg("--runtime-dir")
            .arg(runtime_dir.display().to_string())
            .arg("--model")
            .arg(model_id)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let child = cmd.spawn().map_err(|e| format!("Failed to launch st-worker: {e}"))?;
        let pid = child.id();
        self.workers.insert(
            role,
            ManagedWorker {
                label: label_str,
                child,
                started_at: Instant::now(),
                last_used: Instant::now(),
            },
        );
        Ok(pid)
    }

    /// Terminates a single worker process so 100% of its RAM and GPU VRAM returns to the OS.
    pub fn unload_worker(&mut self, role: WorkerRole) -> bool {
        if let Some(mut w) = self.workers.remove(&role) {
            if let Some(mut stdin) = w.child.stdin.take() {
                let _ = writeln!(stdin, r#"{{"op":"shutdown"}}"#);
            }
            let _ = w.child.kill();
            let _ = w.child.wait();
            true
        } else {
            false
        }
    }

    /// Terminates all active background worker processes.
    pub fn unload_all(&mut self) -> usize {
        let roles: Vec<WorkerRole> = self.workers.keys().copied().collect();
        let mut count = 0;
        for r in roles {
            if self.unload_worker(r) {
                count += 1;
            }
        }
        count
    }

    /// Samples current RAM/CPU metrics, records chart history (unless paused), and enforces
    /// idle auto-unload policy. Returns the list of worker roles auto-unloaded during this tick.
    pub fn tick(&mut self, policy: &PerformancePolicy) -> (PerformanceSnapshot, Vec<WorkerRole>) {
        // Reap any workers that exited unexpectedly.
        let dead: Vec<WorkerRole> = self
            .workers
            .iter_mut()
            .filter_map(|(role, w)| {
                w.child.try_wait().ok().flatten().map(|_| *role)
            })
            .collect();
        for r in dead {
            self.workers.remove(&r);
        }

        // Enforce idle auto-unload policy.
        let mut unloaded = Vec::new();
        if policy.auto_unload_idle && policy.idle_timeout_mins > 0 {
            let limit_secs = u64::from(policy.idle_timeout_mins) * 60;
            let expired: Vec<WorkerRole> = self
                .workers
                .iter()
                .filter_map(|(role, w)| {
                    let allowed = match role {
                        WorkerRole::Asr => policy.auto_unload_asr,
                        WorkerRole::Translation => policy.auto_unload_translation,
                        WorkerRole::Tts => policy.auto_unload_tts,
                    };
                    if allowed && w.last_used.elapsed().as_secs() >= limit_secs {
                        Some(*role)
                    } else {
                        None
                    }
                })
                .collect();
            for r in expired {
                if self.unload_worker(r) {
                    unloaded.push(r);
                }
            }
            if !unloaded.is_empty() && policy.trim_memory_after_unload {
                trim_current_process_memory();
            }
        }

        let snap = self.sample_now(policy);
        if !self.paused {
            if self.history.len() >= 90 {
                self.history.pop_front();
            }
            self.history.push_back(MemorySample {
                app_ram_mb: snap.app_ram_mb,
                workers_ram_mb: snap.total_workers_ram_mb,
            });
        }
        let mut final_snap = snap;
        final_snap.history = self.history.iter().copied().collect();
        (final_snap, unloaded)
    }

    pub fn sample_now(&mut self, policy: &PerformancePolicy) -> PerformanceSnapshot {
        let mut pids: Vec<Pid> = Vec::with_capacity(self.workers.len() + 1);
        pids.push(Pid::from_u32(self.app_pid));
        for w in self.workers.values() {
            pids.push(Pid::from_u32(w.child.id()));
        }
        self.sys
            .refresh_processes(ProcessesToUpdate::Some(&pids), true);

        let (app_ram_mb, app_cpu_pct) = self
            .sys
            .process(Pid::from_u32(self.app_pid))
            .map(|p| (p.memory() as f32 / (1024.0 * 1024.0), p.cpu_usage()))
            .unwrap_or((0.0, 0.0));

        let limit_secs = u64::from(policy.idle_timeout_mins) * 60;
        let mut workers_out = Vec::with_capacity(self.workers.len());
        let mut total_workers_ram_mb = 0.0f32;

        for (&role, w) in &self.workers {
            let pid = w.child.id();
            let (ram_mb, cpu_pct) = self
                .sys
                .process(Pid::from_u32(pid))
                .map(|p| (p.memory() as f32 / (1024.0 * 1024.0), p.cpu_usage()))
                .unwrap_or((0.0, 0.0));
            total_workers_ram_mb += ram_mb;
            let idle_secs = w.last_used.elapsed().as_secs();
            let auto_role = match role {
                WorkerRole::Asr => policy.auto_unload_asr,
                WorkerRole::Translation => policy.auto_unload_translation,
                WorkerRole::Tts => policy.auto_unload_tts,
            };
            let remaining = if policy.auto_unload_idle && auto_role && limit_secs > 0 {
                Some(limit_secs.saturating_sub(idle_secs))
            } else {
                None
            };
            workers_out.push(ActiveWorkerSnapshot {
                role,
                label: w.label.clone(),
                pid,
                ram_mb,
                cpu_pct,
                uptime_secs: w.started_at.elapsed().as_secs(),
                idle_secs,
                auto_unload_remaining_secs: remaining,
            });
        }

        PerformanceSnapshot {
            app_pid: self.app_pid,
            app_ram_mb,
            app_cpu_pct,
            app_uptime_secs: self.app_started_at.elapsed().as_secs(),
            workers: workers_out,
            total_workers_ram_mb,
            history: self.history.iter().copied().collect(),
            paused: self.paused,
        }
    }
}

impl Drop for WorkerManager {
    fn drop(&mut self) {
        self.unload_all();
    }
}

/// Asks the OS to trim unused working-set pages from the current GUI process.
pub fn trim_current_process_memory() -> bool {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        K32EmptyWorkingSet(GetCurrentProcess()) != 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_app_memory_and_runtime_packs() {
        let mut mgr = WorkerManager::new();
        let (snap, unloaded) = mgr.tick(&PerformancePolicy::default());
        assert!(snap.app_pid > 0);
        assert!(snap.app_ram_mb > 0.0);
        assert!(unloaded.is_empty());
        let packs = inspect_runtime_packs(Path::new("."));
        assert_eq!(packs.len(), 3);
    }
}

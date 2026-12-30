use serde::{Deserialize, Serialize};
use std::process::Command;
use sysinfo::System;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeAccelerator {
    Cuda,
    Vulkan,
    Metal,
    DirectMl,
    CoreMl,
    Auto,
    GpuRequested,
    Cpu,
}

impl RuntimeAccelerator {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Cuda => "CUDA GPU",
            Self::Vulkan => "Vulkan GPU",
            Self::Metal => "Apple Metal GPU",
            Self::DirectMl => "DirectML GPU",
            Self::CoreMl => "Apple CoreML",
            Self::Cpu => "CPU",
            Self::Auto => "Automatic",
            Self::GpuRequested => "GPU requested",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub vram_total_mb: Option<u64>,
    pub vram_used_mb: Option<u64>,
    pub compute_util_pct: Option<u8>,
    pub accelerator: RuntimeAccelerator,
}

/// Real-time hardware & inference telemetry snapshot — directly solves Issue #81
/// ("如何确定显卡是否在运行" / verifying GPU execution vs Windows Task Manager's 3D graph).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub gpus: Vec<GpuInfo>,
    pub active_accelerator: RuntimeAccelerator,
    /// Last observed inference Real-Time Factor (e.g. `0.12` means 8.3x faster than real-time).
    pub last_rtf: Option<f32>,
    pub last_inference_ms: Option<u64>,
    pub active_model_label: Option<String>,
}

impl TelemetrySnapshot {
    pub fn primary_gpu(&self) -> Option<&GpuInfo> {
        self.gpus.first()
    }

    pub fn status_pill_text(&self) -> String {
        if let Some(gpu) = self.primary_gpu() {
            let vram = match (gpu.vram_used_mb, gpu.vram_total_mb) {
                (Some(used), Some(total)) => {
                    format!(
                        " • {:.1}/{:.1} GB VRAM",
                        used as f32 / 1024.0,
                        total as f32 / 1024.0
                    )
                }
                (None, Some(total)) => format!(" • {:.1} GB VRAM", total as f32 / 1024.0),
                _ => String::new(),
            };
            let util = gpu
                .compute_util_pct
                .map(|u| format!(" • {u}% Compute"))
                .unwrap_or_default();
            let rtf = self
                .last_rtf
                .map(|r| format!(" • {r:.2}x RTF"))
                .unwrap_or_default();
            format!(
                "{}: {}{}{}{}",
                self.active_accelerator.label(),
                gpu.name,
                vram,
                util,
                rtf
            )
        } else {
            let rtf = self
                .last_rtf
                .map(|r| format!(" • {r:.2}x RTF"))
                .unwrap_or_default();
            format!("CPU: {} ({} cores){}", self.cpu_brand, self.cpu_cores, rtf)
        }
    }

    /// Format the bottom status bar text using either a user-defined template with placeholders
    /// (`{accel}`, `{gpu}`, `{cpu}`, `{cores}`, `{vram}`, `{vram_used}`, `{vram_total}`, `{util}`,
    /// `{ram}`, `{ram_used}`, `{ram_total}`, `{rtf}`, `{model}`, `{asr}`, `{tts}`, `{status}`)
    /// or the default hardware summary when `template` is blank.
    pub fn format_status_text(
        &self,
        template: &str,
        active_asr: &str,
        active_tts: &str,
        recording: bool,
    ) -> String {
        let trimmed = template.trim();
        if trimmed.is_empty() {
            return self.status_pill_text();
        }
        let gpu_opt = self.primary_gpu();
        let gpu_name = gpu_opt
            .map(|g| g.name.as_str())
            .unwrap_or(self.cpu_brand.as_str());
        let vram_used = gpu_opt
            .and_then(|g| g.vram_used_mb)
            .map(|mb| format!("{:.1} GB", mb as f32 / 1024.0))
            .unwrap_or_else(|| "N/A".into());
        let vram_total = gpu_opt
            .and_then(|g| g.vram_total_mb)
            .map(|mb| format!("{:.1} GB", mb as f32 / 1024.0))
            .unwrap_or_else(|| "N/A".into());
        let vram = match gpu_opt.map(|g| (g.vram_used_mb, g.vram_total_mb)) {
            Some((Some(used), Some(total))) => {
                format!(
                    "{:.1}/{:.1} GB",
                    used as f32 / 1024.0,
                    total as f32 / 1024.0
                )
            }
            Some((None, Some(total))) => format!("{:.1} GB", total as f32 / 1024.0),
            _ => "N/A".into(),
        };
        let util = gpu_opt
            .and_then(|g| g.compute_util_pct)
            .map(|u| format!("{u}%"))
            .unwrap_or_else(|| "N/A".into());
        let ram_used = format!("{:.1} GB", self.ram_used_mb as f32 / 1024.0);
        let ram_total = format!("{:.1} GB", self.ram_total_mb as f32 / 1024.0);
        let ram = format!(
            "{:.1}/{:.1} GB",
            self.ram_used_mb as f32 / 1024.0,
            self.ram_total_mb as f32 / 1024.0
        );
        let rtf = self
            .last_rtf
            .map(|r| format!("{r:.2}x"))
            .unwrap_or_else(|| "--".into());
        let model = self.active_model_label.as_deref().unwrap_or("Idle");
        let status = if recording { "LIVE" } else { "Idle" };

        trimmed
            .replace("{accel}", self.active_accelerator.label())
            .replace("{gpu}", gpu_name)
            .replace("{cpu}", &self.cpu_brand)
            .replace("{cores}", &self.cpu_cores.to_string())
            .replace("{vram}", &vram)
            .replace("{vram_used}", &vram_used)
            .replace("{vram_total}", &vram_total)
            .replace("{util}", &util)
            .replace("{ram}", &ram)
            .replace("{ram_used}", &ram_used)
            .replace("{ram_total}", &ram_total)
            .replace("{rtf}", &rtf)
            .replace("{model}", model)
            .replace("{asr}", active_asr)
            .replace("{tts}", active_tts)
            .replace("{status}", status)
    }

    /// Collect a fresh telemetry snapshot off-lock (safe for background threads) while
    /// preserving the last inference stats from the previous snapshot.
    pub fn probe_background(prev: &TelemetrySnapshot) -> TelemetrySnapshot {
        let mut sys = System::new_all().unwrap_or_else(|_| System::new().expect("sysinfo init"));
        sys.refresh_memory();
        let cpu_brand = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| prev.cpu_brand.clone());
        let cpu_cores = sys.cpus().len().max(1);
        let ram_total_mb = sys.total_memory() / (1024 * 1024);
        let ram_used_mb = sys.used_memory() / (1024 * 1024);
        let gpus = probe_gpus();
        let active_accelerator = if prev.last_inference_ms.is_some() {
            prev.active_accelerator.clone()
        } else {
            gpus.first()
                .map(|g| g.accelerator.clone())
                .unwrap_or(RuntimeAccelerator::Cpu)
        };
        TelemetrySnapshot {
            cpu_brand,
            cpu_cores,
            ram_used_mb,
            ram_total_mb,
            gpus,
            active_accelerator,
            last_rtf: prev.last_rtf,
            last_inference_ms: prev.last_inference_ms,
            active_model_label: prev.active_model_label.clone(),
        }
    }
}

/// Short, on-demand sample for the model guide. Keep this separate from the
/// status bar: the guide needs peaks, while the bar shows current usage.
#[derive(Clone)]
pub struct LoadSample {
    pub hardware: TelemetrySnapshot,
    pub cpu_peak: u8,
}

impl LoadSample {
    /// Call only on a background worker. Avoid collecting other process data.
    pub fn measure(mut hardware: TelemetrySnapshot) -> Option<Self> {
        let mut sys = System::new().ok()?;
        sys.refresh_cpu_usage();
        let mut cpu_peak = 0;
        for i in 0..4 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            if sys.cpus().is_empty() || sys.total_memory() == 0 {
                return None;
            }
            cpu_peak = cpu_peak.max(sys.global_cpu_usage().ceil().clamp(0., 100.) as u8);
            hardware.cpu_cores = sys.cpus().len();
            hardware.ram_total_mb = sys.total_memory() / (1024 * 1024);
            let used = hardware
                .ram_total_mb
                .saturating_sub(sys.available_memory() / (1024 * 1024));
            let gpus = probe_gpus();
            if i == 0 {
                hardware.ram_used_mb = used;
                hardware.gpus = gpus;
            } else {
                hardware.ram_used_mb = hardware.ram_used_mb.max(used);
                for (j, gpu) in hardware.gpus.iter_mut().enumerate() {
                    let Some(next) = gpus
                        .get(j)
                        .filter(|g| g.name == gpu.name && g.vram_total_mb == gpu.vram_total_mb)
                    else {
                        gpu.vram_used_mb = None;
                        gpu.compute_util_pct = None;
                        continue;
                    };
                    gpu.vram_used_mb = gpu
                        .vram_used_mb
                        .zip(next.vram_used_mb)
                        .map(|(a, b)| a.max(b));
                    gpu.compute_util_pct = gpu
                        .compute_util_pct
                        .zip(next.compute_util_pct)
                        .map(|(a, b)| a.max(b));
                }
            }
        }
        Some(Self { hardware, cpu_peak })
    }
}

pub struct HardwareTelemetry {
    sys: System,
    last_rtf: Option<f32>,
    last_inference_ms: Option<u64>,
    active_model_label: Option<String>,
    active_accelerator: RuntimeAccelerator,
}

impl Default for HardwareTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareTelemetry {
    pub fn new() -> Self {
        let mut sys = System::new_all().unwrap_or_else(|_| System::new().expect("sysinfo init"));
        sys.refresh_memory();
        let gpus = probe_gpus();
        let active_accelerator = gpus
            .first()
            .map(|g| g.accelerator.clone())
            .unwrap_or(RuntimeAccelerator::Cpu);
        Self {
            sys,
            last_rtf: None,
            last_inference_ms: None,
            active_model_label: None,
            active_accelerator,
        }
    }

    pub fn record_inference(
        &mut self,
        model_label: impl Into<String>,
        accelerator: RuntimeAccelerator,
        audio_duration_ms: u64,
        inference_ms: u64,
    ) {
        self.active_model_label = Some(model_label.into());
        self.active_accelerator = accelerator;
        self.last_inference_ms = Some(inference_ms);
        if audio_duration_ms > 0 {
            self.last_rtf = Some(inference_ms as f32 / audio_duration_ms as f32);
        }
    }

    pub fn snapshot(&mut self) -> TelemetrySnapshot {
        self.sys.refresh_memory();
        let cpu_brand = self
            .sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown CPU".into());
        let cpu_cores = self.sys.cpus().len().max(1);
        let ram_total_mb = self.sys.total_memory() / (1024 * 1024);
        let ram_used_mb = self.sys.used_memory() / (1024 * 1024);
        let gpus = probe_gpus();

        TelemetrySnapshot {
            cpu_brand,
            cpu_cores,
            ram_used_mb,
            ram_total_mb,
            gpus,
            active_accelerator: self.active_accelerator.clone(),
            last_rtf: self.last_rtf,
            last_inference_ms: self.last_inference_ms,
            active_model_label: self.active_model_label.clone(),
        }
    }
}

/// Non-intrusive, cross-platform GPU probe (works even without NVML DLLs installed).
fn probe_gpus() -> Vec<GpuInfo> {
    let mut gpus = Vec::new();

    // 1. NVIDIA via nvidia-smi (Windows & Linux) — gives exact VRAM used/total + Compute %.
    if let Ok(output) = no_console_cmd("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.used,utilization.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let parts: Vec<&str> = line.split(',').map(str::trim).collect();
                if parts.len() >= 4 {
                    gpus.push(GpuInfo {
                        name: parts[0].to_string(),
                        vendor: "NVIDIA".into(),
                        vram_total_mb: parts[1].parse().ok(),
                        vram_used_mb: parts[2].parse().ok(),
                        compute_util_pct: parts[3].parse().ok(),
                        accelerator: RuntimeAccelerator::Cuda,
                    });
                }
            }
        }
    }

    // 2. macOS Apple Silicon / Metal fallback
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if gpus.is_empty() {
        gpus.push(GpuInfo {
            name: "Apple Silicon / Metal GPU".into(),
            vendor: "Apple".into(),
            vram_total_mb: None,
            vram_used_mb: None,
            compute_util_pct: None,
            accelerator: RuntimeAccelerator::Metal,
        });
    }

    gpus
}

fn no_console_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_bar_custom_template_substitutes_all_placeholders() {
        let snap = TelemetrySnapshot {
            cpu_brand: "Ryzen 7".into(),
            cpu_cores: 16,
            ram_used_mb: 16384,
            ram_total_mb: 32768,
            gpus: vec![GpuInfo {
                name: "RTX 4070".into(),
                vendor: "NVIDIA".into(),
                vram_total_mb: Some(12288),
                vram_used_mb: Some(3072),
                compute_util_pct: Some(24),
                accelerator: RuntimeAccelerator::Cuda,
            }],
            active_accelerator: RuntimeAccelerator::Cuda,
            last_rtf: Some(0.18),
            last_inference_ms: Some(120),
            active_model_label: Some("Whisper Small".into()),
        };
        assert_eq!(
            snap.format_status_text("", "Whisper", "Kokoro", false),
            snap.status_pill_text()
        );
        let custom = snap.format_status_text(
            "{gpu} | VRAM {vram} ({util}) | RAM {ram} | {status} · {asr} / {tts}",
            "Whisper Small",
            "Kokoro JA",
            true,
        );
        assert_eq!(
            custom,
            "RTX 4070 | VRAM 3.0/12.0 GB (24%) | RAM 16.0/32.0 GB | LIVE · Whisper Small / Kokoro JA"
        );
    }
}

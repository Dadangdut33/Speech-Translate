//! Ordered candidates for a single device. The caller checks language, catalog
//! availability and platform support before presenting the first match.
use super::whisper_reference;
use st_core::RustEngine;
use st_models::{GpuInfo, RuntimeAccelerator, RuntimePackId as Pack};

pub(super) struct Candidate {
    pub id: &'static str,
    pub pack: Pack,
    pub mib: u64,
    pub tier: u8,
    pub reason: &'static str,
}

const WHISPER: [(&str, u64, u8); 5] = [
    ("whisper-large-v3", 3994, 5),
    ("whisper-medium", 2151, 3),
    ("whisper-small", 852, 2),
    ("whisper-base", 388, 1),
    ("whisper-tiny", 273, 0),
];

pub(super) fn cpu_candidates(
    free: u64,
    threads: usize,
    english: bool,
    european: bool,
    batch: bool,
) -> Vec<Candidate> {
    // Reserve a quarter of available RAM for capture, decoding and other apps.
    let budget = free - free / 4;
    let mut options = Vec::new();
    let mut trit = |id, mib, reason, tier| {
        if budget >= mib {
            options.push(Candidate {
                id,
                pack: Pack::Speech(RustEngine::Trit),
                mib,
                tier,
                reason,
            });
        }
    };
    if european && !batch {
        trit(
            "trit-parakeet",
            528,
            "Parakeet Redux supports 25 European languages with a small working set.",
            2,
        );
    }
    if english && !batch {
        trit(
            "trit-moonshine",
            211,
            "Compact English recognizer for low-memory capture.",
            1,
        );
    }
    let cap = if batch {
        5
    } else if threads >= 12 {
        2
    } else if threads >= 4 {
        1
    } else {
        0
    };
    for (id, mib, tier) in WHISPER {
        if tier > cap || mib > budget {
            continue;
        }
        let reason = if batch {
            "Largest Whisper tier within the CPU memory budget."
        } else {
            "Limits decoding work based on available CPU threads and memory."
        };
        options.push(Candidate {
            id,
            pack: Pack::WhisperCpu,
            mib,
            tier,
            reason,
        });
    }
    if budget >= 205 {
        options.push(Candidate {
            id: "trit-whisper",
            pack: Pack::Speech(RustEngine::Trit),
            mib: 205,
            tier: 0,
            reason: "Compact multilingual fallback for limited RAM.",
        });
    }
    options
}

pub(super) fn gpu_candidates(gpu: Option<&GpuInfo>, free_ram: u64, batch: bool) -> Vec<Candidate> {
    let Some(gpu) = gpu else { return Vec::new() };
    let pack = match gpu.accelerator {
        RuntimeAccelerator::Cuda => Pack::WhisperCuda,
        RuntimeAccelerator::Metal => Pack::WhisperMetal,
        RuntimeAccelerator::Vulkan => Pack::WhisperVulkan,
        _ => return Vec::new(),
    };
    let budget = if pack == Pack::WhisperMetal {
        free_ram - free_ram / 4
    } else if let Some((total, used)) = gpu.vram_total_mb.zip(gpu.vram_used_mb) {
        let free = total.saturating_sub(used);
        free - free / 8
    } else {
        return Vec::new();
    };
    let mut options = Vec::new();
    for (id, tier, host_mib) in [
        ("whisper-large-v3", 5, 3994),
        ("whisper-large-v3-turbo", 4, 2151),
        ("whisper-medium", 3, 2151),
        ("whisper-small", 2, 852),
        ("whisper-base", 1, 388),
    ] {
        if !batch && matches!(tier, 5 | 3) {
            continue;
        }
        let Some(gib) = whisper_reference(id) else {
            continue;
        };
        let mib = gib * 1024;
        if mib > budget || free_ram < host_mib {
            continue;
        }
        let reason = match tier {
            4 => "Turbo reduces decoding work while retaining multilingual transcription.",
            _ if batch => "Largest Whisper tier within the GPU memory budget.",
            _ => "Smaller Whisper model for responsive live transcription.",
        };
        options.push(Candidate {
            id,
            pack,
            mib,
            tier,
            reason,
        });
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thread_and_language_limits() {
        assert!(cpu_candidates(0, 8, true, true, false).is_empty());
        assert_eq!(
            cpu_candidates(4096, 8, true, true, false)[0].id,
            "trit-parakeet"
        );
        assert_eq!(
            cpu_candidates(4096, 8, false, false, false)[0].id,
            "whisper-base"
        );
        assert_eq!(
            cpu_candidates(4096, 16, false, false, false)[0].id,
            "whisper-small"
        );
        assert_eq!(
            cpu_candidates(4096, 8, false, false, true)[0].id,
            "whisper-medium"
        );
    }
    #[test]
    fn require_known_headroom_and_use_shared_memory_for_metal() {
        assert!(gpu_candidates(None, 8192, true).is_empty());
        let mut gpu = GpuInfo {
            name: "test".into(),
            vendor: String::new(),
            accelerator: RuntimeAccelerator::Cuda,
            vram_total_mb: Some(16384),
            vram_used_mb: None,
            compute_util_pct: None,
        };
        assert!(gpu_candidates(Some(&gpu), 8192, false).is_empty());
        gpu.vram_used_mb = Some(1024);
        assert_eq!(
            gpu_candidates(Some(&gpu), 8192, false)[0].id,
            "whisper-large-v3-turbo"
        );
        assert_eq!(
            gpu_candidates(Some(&gpu), 8192, true)[0].id,
            "whisper-large-v3"
        );
        gpu.vram_used_mb = Some(16000);
        assert!(gpu_candidates(Some(&gpu), 8192, true).is_empty());
        gpu.accelerator = RuntimeAccelerator::Metal;
        assert_eq!(
            gpu_candidates(Some(&gpu), 8192, false)[0].pack,
            Pack::WhisperMetal
        );
    }
}

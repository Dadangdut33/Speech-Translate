//! Live capture shares the machine with foreground apps. Use memory as a
//! guardrail and actual live timings to reject slow choices. Batch is allowed
//! to run slower than real time and has a separate memory budget.
use super::whisper_reference;
use crate::state::recommendations::Pace;
use st_core::RustEngine;
use st_models::{RuntimeAccelerator as Device, RuntimePackId as Pack, TelemetrySnapshot};

pub(super) struct Candidate {
    pub id: &'static str,
    pub pack: Pack,
    pub mib: u64,
    pub tier: u8,
    pub reason: &'static str,
}

/// The live figures are conservative planning allowances, not measured
/// GGML allocations. Never infer a working set from the download size.
const LIVE: [(&str, u64, u8); 3] = [
    ("whisper-small-q5_1", 852, 2),
    ("whisper-base-q5_1", 388, 1),
    ("whisper-tiny-q5_1", 273, 0),
];
const BATCH: [(&str, u64, u8); 5] = [
    ("whisper-large-v3", 3994, 5),
    ("whisper-medium", 2151, 3),
    ("whisper-small", 852, 2),
    ("whisper-base", 388, 1),
    ("whisper-tiny", 273, 0),
];

pub(super) struct Workload<'a> {
    pub hw: &'a TelemetrySnapshot,
    pub cpu_peak: Option<u8>,
    pub batch: bool,
    pub keep_gpu_free: bool,
    pub pace: Option<Pace<'a>>,
}

impl Workload<'_> {
    pub fn ram_budget(&self) -> u64 {
        let free = self.hw.ram_total_mb.saturating_sub(self.hw.ram_used_mb);
        if self.batch {
            free.saturating_sub(1024.max(free / 4))
        } else {
            free.saturating_sub(1536.max(free / 2))
        }
    }

    pub fn gpu_budget(&self) -> Option<u64> {
        let g = self.hw.primary_gpu()?;
        if g.accelerator == Device::Metal {
            return Some(self.ram_budget());
        }
        let free = g.vram_total_mb?.saturating_sub(g.vram_used_mb?);
        Some(if self.batch {
            free.saturating_sub(1024.max(free / 4))
        } else {
            free.saturating_sub(2048.max(free / 2))
        })
    }

    pub fn gpu_block(&self) -> Option<&'static str> {
        let gpu = self.hw.primary_gpu()?;
        if !self.batch && self.keep_gpu_free {
            return Some("GPU reserved for other apps.");
        }
        if !matches!(
            gpu.accelerator,
            Device::Cuda | Device::Vulkan | Device::Metal
        ) {
            return Some("No matching GPU runtime.");
        }
        if !self.batch && gpu.compute_util_pct.is_some_and(|p| p >= 70) {
            return Some("High GPU activity. Try CPU or recheck after other apps finish.");
        }
        match self.gpu_budget() {
            None => Some("Free VRAM unknown. Check the driver before using GPU inference."),
            Some(n) if n < 1024 => {
                Some("Too little GPU memory remains after reserving space for other apps.")
            }
            _ => None,
        }
    }

    pub fn cpu_candidates(&self, english: bool, european: bool) -> Vec<Candidate> {
        let budget = self.ram_budget();
        let mut options = Vec::new();
        let load = self.cpu_peak.unwrap_or(50);
        if !self.batch && load >= 85 {
            return options;
        }
        let spare = self
            .hw
            .cpu_cores
            .saturating_mul(100 - load.min(100) as usize)
            / 100;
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
        if european && !self.batch && spare >= 2 && load < 65 {
            trit(
                "trit-parakeet",
                528,
                "Compact recognizer for 25 European languages.",
                2,
            );
        }
        if english && !self.batch {
            trit(
                "trit-moonshine",
                211,
                "Lightweight English option for a shared CPU.",
                1,
            );
        }
        let cap = if self.batch {
            5
        } else if spare >= 3 && load < 65 {
            1
        } else {
            0
        };
        let tiers: &[_] = if self.batch { &BATCH } else { &LIVE };
        for &(id, mib, tier) in tiers {
            if tier > cap || mib > budget {
                continue;
            }
            let reason = if self.batch {
                "Largest Whisper tier within the CPU memory budget."
            } else if tier == 0 {
                "Smallest Whisper option to limit CPU contention."
            } else {
                "Compact multilingual model for a shared CPU."
            };
            options.push(Candidate {
                id,
                pack: Pack::WhisperCpu,
                mib,
                tier,
                reason,
            });
        }
        if budget >= 205 && self.batch {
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

    pub fn gpu_candidates(&self) -> Vec<Candidate> {
        let mut options = Vec::new();
        let Some(gpu) = self.hw.primary_gpu() else {
            return options;
        };
        if self.gpu_block().is_some() {
            return options;
        }
        let pack = match gpu.accelerator {
            Device::Cuda => Pack::WhisperCuda,
            Device::Metal => Pack::WhisperMetal,
            Device::Vulkan => Pack::WhisperVulkan,
            _ => return options,
        };
        let budget = self.gpu_budget().unwrap_or_default();
        let ram = self.ram_budget();
        if !self.batch {
            // Unknown compute load is common on shared-memory devices.
            // Start with Base there. Even idle high-end GPUs start at Small.
            let quiet = gpu.compute_util_pct.is_some_and(|p| p < 35);
            for (id, host, tier) in LIVE {
                let mib = if tier == 2 { 2048 } else { 1024 };
                if host > ram || mib > budget || (tier == 2 && !quiet) {
                    continue;
                }
                let reason = match tier {
                    2 => "Low GPU activity leaves room for a compact multilingual model.",
                    1 => "Base keeps decoding work low while sharing the GPU.",
                    _ => "Tiny reduces decoding work on short phrases.",
                };
                options.push(Candidate {
                    id,
                    pack,
                    mib,
                    tier,
                    reason,
                });
            }
        } else {
            for (id, tier, host) in [
                ("whisper-large-v3", 5, 3994),
                ("whisper-large-v3-turbo", 4, 2151),
                ("whisper-medium", 3, 2151),
                ("whisper-small", 2, 852),
                ("whisper-base", 1, 388),
            ] {
                let Some(gib) = whisper_reference(id) else {
                    continue;
                };
                let mib = gib * 1024;
                if mib <= budget && host <= ram {
                    options.push(Candidate {
                        id,
                        pack,
                        mib,
                        tier,
                        reason: "Largest batch tier within both memory budgets.",
                    });
                }
            }
        }
        options
    }

    /// Favor a proven lightweight model over an untested upgrade. Only
    /// compare timings for the exact runtime the app used on this machine.
    pub fn proven(&self, id: &str, pack: Pack) -> bool {
        !self.batch
            && self.pace.as_ref().is_some_and(|p| {
                p.chunks >= 5 && !p.slow() && p.model == id && same_device(pack, p.accelerator)
            })
    }

    /// A slow Base run rules out both Base and Small on that device.
    pub fn too_slow(&self, candidate: &Candidate, pack: Pack) -> bool {
        let Some(p) = &self.pace else {
            return false;
        };
        if self.batch || !p.slow() || !same_device(pack, p.accelerator) {
            return false;
        }
        if candidate.id == p.model {
            return true;
        }
        if !candidate.id.starts_with("whisper-") {
            return false;
        }
        let Some(name) = p.model.strip_prefix("whisper-") else {
            return false;
        };
        match name.split(['-', '.']).next() {
            Some("tiny") => true,
            Some("base") => candidate.tier >= 1,
            Some("small") => candidate.tier >= 2,
            _ => false,
        }
    }
}

fn same_device(pack: Pack, device: &Device) -> bool {
    match pack {
        Pack::WhisperCuda => device == &Device::Cuda,
        Pack::WhisperMetal => device == &Device::Metal,
        Pack::WhisperVulkan => device == &Device::Vulkan,
        Pack::WhisperCpu | Pack::Speech(RustEngine::Trit) => device == &Device::Cpu,
        _ => false,
    }
}

#[cfg(test)]
mod tests;

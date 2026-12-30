use super::*;
use st_models::GpuInfo;

fn hardware() -> TelemetrySnapshot {
    TelemetrySnapshot {
        cpu_brand: "Test".into(),
        cpu_cores: 8,
        ram_total_mb: 16384,
        ram_used_mb: 4096,
        active_accelerator: Device::Cpu,
        last_rtf: None,
        last_inference_ms: None,
        active_model_label: None,
        gpus: vec![GpuInfo {
            name: "Test".into(),
            vendor: String::new(),
            vram_total_mb: Some(8192),
            vram_used_mb: Some(1024),
            compute_util_pct: Some(10),
            accelerator: Device::Cuda,
        }],
    }
}
fn live(hw: &TelemetrySnapshot) -> Workload<'_> {
    Workload {
        hw,
        cpu_peak: Some(25),
        batch: false,
        keep_gpu_free: false,
        pace: None,
    }
}

#[test]
fn eight_gib_is_not_a_speed_benchmark() {
    let mut hw = hardware();
    assert_eq!(live(&hw).gpu_budget(), Some(3584));
    assert_eq!(live(&hw).gpu_candidates()[0].id, "whisper-small-q5_1");
    hw.gpus[0].compute_util_pct = Some(55);
    assert_eq!(live(&hw).gpu_candidates()[0].id, "whisper-base-q5_1");
    hw.gpus[0].compute_util_pct = Some(90);
    assert!(live(&hw).gpu_candidates().is_empty());
    hw.gpus[0].compute_util_pct = None;
    assert_eq!(live(&hw).gpu_candidates()[0].id, "whisper-base-q5_1");
    hw.gpus[0].vram_used_mb = Some(5600);
    assert!(live(&hw).gpu_candidates().is_empty());
    hw.gpus[0].vram_used_mb = None;
    assert!(live(&hw).gpu_candidates().is_empty());
}

#[test]
fn separate_batch_and_shared_memory_limits() {
    let mut hw = hardware();
    hw.gpus[0].vram_total_mb = Some(24576);
    let mut workload = live(&hw);
    assert_eq!(workload.gpu_candidates()[0].tier, 2);
    workload.keep_gpu_free = true;
    assert!(workload.gpu_candidates().is_empty());
    workload.batch = true;
    assert_eq!(workload.gpu_candidates()[0].id, "whisper-large-v3");
    hw.gpus[0].accelerator = Device::Metal;
    assert_eq!(live(&hw).gpu_budget(), Some(live(&hw).ram_budget()));
    hw.ram_used_mb = 15500;
    assert!(live(&hw).gpu_candidates().is_empty());
    assert!(live(&hw).cpu_candidates(true, true).is_empty());
}

#[test]
fn cpu_load_and_language_affect_live_capture() {
    let mut hw = hardware();
    hw.gpus.clear();
    let mut w = live(&hw);
    assert!(w.gpu_candidates().is_empty());
    assert_eq!(w.cpu_candidates(false, true)[0].id, "trit-parakeet");
    assert_eq!(w.cpu_candidates(false, false)[0].id, "whisper-base-q5_1");
    w.cpu_peak = Some(76);
    assert_eq!(w.cpu_candidates(true, true)[0].id, "trit-moonshine");
    assert_eq!(w.cpu_candidates(false, false)[0].id, "whisper-tiny-q5_1");
    w.cpu_peak = Some(95);
    assert!(w.cpu_candidates(true, true).is_empty());
}

#[test]
fn slow_measurements_only_demote_matching_device_in_live_mode() {
    let hw = hardware();
    let mut w = live(&hw);
    w.pace = Some(Pace {
        model: "whisper-base",
        accelerator: &Device::Cuda,
        chunks: 8,
        ratio: 0.96,
        delay_ms: 900,
    });
    let picks = w.gpu_candidates();
    assert!(w.too_slow(&picks[0], Pack::WhisperCuda));
    assert!(w.too_slow(&picks[1], Pack::WhisperCuda));
    assert!(!w.too_slow(&picks[2], Pack::WhisperCuda));
    assert!(!w.too_slow(&picks[1], Pack::WhisperCpu));
    w.batch = true;
    assert!(!w.too_slow(&picks[1], Pack::WhisperCuda));
}

#[test]
fn a_working_model_has_priority_on_the_device_that_ran_it() {
    let hw = hardware();
    let mut w = live(&hw);
    w.pace = Some(Pace {
        model: "whisper-base-q5_1",
        accelerator: &Device::Cuda,
        chunks: 8,
        ratio: 0.26,
        delay_ms: 500,
    });
    assert!(w.proven("whisper-base-q5_1", Pack::WhisperCuda));
    assert!(!w.proven("whisper-base-q5_1", Pack::WhisperCpu));
    assert!(!w.proven("whisper-small-q5_1", Pack::WhisperCuda));
    w.batch = true;
    assert!(!w.proven("whisper-base-q5_1", Pack::WhisperCuda));
}

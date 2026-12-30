use cpal::traits::{DeviceTrait, HostTrait};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioDeviceKind {
    Microphone,
    SystemLoopback,
    Output,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: AudioDeviceKind,
    pub is_default: bool,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
}

/// Enumerate microphones, system audio loopback devices, and playback outputs across
/// Windows (WASAPI loopback, fixes #87), Linux (PipeWire/PulseAudio `.monitor`), and macOS.
pub fn list_audio_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let mut devices = Vec::new();

    let default_in = host.default_input_device().map(|d| d.to_string());
    let default_out = host.default_output_device().map(|d| d.to_string());

    if let Ok(inputs) = host.input_devices() {
        for dev in inputs {
            let name = dev.to_string();
            let cfg = dev.default_input_config().ok();
            let is_monitor = is_monitor(&name);
            let kind = if is_monitor {
                AudioDeviceKind::SystemLoopback
            } else {
                AudioDeviceKind::Microphone
            };
            devices.push(AudioDeviceInfo {
                id: format!("{kind:?}:{name}"),
                is_default: default_in.as_deref() == Some(name.as_str()),
                name,
                kind,
                sample_rate: cfg.as_ref().map(|c| c.sample_rate()),
                channels: cfg.as_ref().map(|c| c.channels()),
            });
        }
    }

    if let Ok(outputs) = host.output_devices() {
        for dev in outputs {
            let name = dev.to_string();
            let cfg = dev.default_output_config().ok();
            let is_default = default_out.as_deref() == Some(name.as_str());

            // On Windows WASAPI, every render/output device is directly usable as a loopback capture source!
            #[cfg(target_os = "windows")]
            devices.push(AudioDeviceInfo {
                id: format!("SystemLoopback:{name}"),
                name: format!("{name} (WASAPI Loopback)"),
                kind: AudioDeviceKind::SystemLoopback,
                is_default,
                sample_rate: cfg.as_ref().map(|c| c.sample_rate()),
                channels: cfg.as_ref().map(|c| c.channels()),
            });

            devices.push(AudioDeviceInfo {
                id: format!("Output:{name}"),
                name,
                kind: AudioDeviceKind::Output,
                is_default,
                sample_rate: cfg.as_ref().map(|c| c.sample_rate()),
                channels: cfg.as_ref().map(|c| c.channels()),
            });
        }
    }

    devices
}

pub(crate) fn is_monitor(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["monitor", "loopback", "blackhole", "stereo mix"]
        .iter()
        .any(|word| lower.contains(word))
}

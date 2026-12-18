pub mod capture;
pub mod decode;
pub mod devices;
pub mod playback;
pub mod vad;

pub use capture::{AudioCaptureHandle, AudioCaptureMetrics, CaptureError, CapturedSegment};
pub use decode::{DecodedAudio, DecodeError, compute_waveform_peaks, decode_file_to_16khz_mono};
pub use devices::{AudioDeviceInfo, AudioDeviceKind, list_audio_devices};
pub use playback::AudioPlayer;
pub use vad::{
    SpeechSegmenter, TARGET_SAMPLE_RATE, VAD_FRAME_SAMPLES, VadFrameResult, segment_decoded_audio,
};

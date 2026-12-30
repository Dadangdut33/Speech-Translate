pub mod capture;
pub mod decode;
pub mod devices;
pub mod playback;
pub mod preprocess;
pub mod sounds;
pub mod vad;

pub use capture::{AudioCaptureHandle, AudioCaptureMetrics, CaptureError, CapturedSegment};
pub use decode::{
    DecodeError, DecodedAudio, audio_streams, compute_waveform_peaks, decode_audio_stream,
    decode_file_to_16khz_mono,
};
pub use devices::{AudioDeviceInfo, AudioDeviceKind, list_audio_devices};
pub use playback::AudioPlayer;
pub use preprocess::{PreprocessFrameMetrics, VoicePreprocessor};
pub use sounds::{
    BUILTIN_SOUNDS, BuiltinSound, next_builtin_sound_id, play_sound_cue, sound_label,
};
pub use vad::{
    SpeechSegmenter, TARGET_SAMPLE_RATE, VAD_FRAME_SAMPLES, VadFrameResult, segment_decoded_audio,
};

use ort::{session::Session, value::Tensor};
use st_audio::vad::{VAD_FRAME_SAMPLES, VoiceDetector};

/// Silero's 16 kHz graph expects 64 samples of left context and a recurrent
/// state for each successive 512-sample frame. Streams must never share these.
pub(super) fn detector(mut session: Session) -> VoiceDetector {
    let mut state = vec![0f32; 256];
    let mut context = [0f32; 64];
    Box::new(move |frame| {
        if frame.len() != VAD_FRAME_SAMPLES {
            return Err("Invalid Silero frame length".into());
        }
        let input = Tensor::from_array(([1, 576], [context.as_slice(), frame].concat()))
            .map_err(|e| e.to_string())?;
        let hidden = Tensor::from_array(([2, 1, 128], state.clone())).map_err(|e| e.to_string())?;
        let sr = Tensor::from_array(((), vec![16000i64])).map_err(|e| e.to_string())?;
        let outputs = session
            .run(ort::inputs!["input"=>input,"state"=>hidden,"sr"=>sr])
            .map_err(|e| e.to_string())?;
        let score = outputs
            .get("output")
            .and_then(|v| v.try_extract_tensor::<f32>().ok())
            .and_then(|(_, v)| v.first().copied())
            .filter(|p| (0.0..=1.0).contains(p))
            .ok_or("Invalid Silero speech probability")?;
        let (_, next) = outputs
            .get("stateN")
            .ok_or("Missing Silero state")?
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        if next.len() != state.len() {
            return Err("Unexpected Silero state size".into());
        }
        state.copy_from_slice(next);
        context.copy_from_slice(&frame[VAD_FRAME_SAMPLES - 64..]);
        Ok(score)
    })
}

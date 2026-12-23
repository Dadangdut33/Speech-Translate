//! Local-only entrypoint compiled alongside Candle's pinned Voxtral example.
use anyhow::{Context, Result, ensure};

mod model;
mod download {
    use anyhow::{Context, Result};
    use std::path::PathBuf;

    pub fn model_files(_: &str) -> Result<((PathBuf, Vec<PathBuf>), PathBuf)> {
        let dir = PathBuf::from(std::env::var_os("ST_MODEL_DIR").context("Missing ST_MODEL_DIR")?);
        let weights = vec![
            dir.join("model-00001-of-00002.safetensors"),
            dir.join("model-00002-of-00002.safetensors"),
        ];
        Ok(((dir.join("config.json"), weights), dir.join("tekken.json")))
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = std::path::PathBuf::from(args.next().context("Missing WAV")?);
    let cpu = args.any(|a| a == "--cpu");
    let (samples, rate) = candle_examples::audio::pcm_decode(input)?;
    ensure!(!samples.is_empty(), "Empty WAV");
    let mut model = model::VoxtralModel::new("mistralai/Voxtral-Mini-3B-2507", cpu)?;
    let cuda = model.device().is_cuda();
    ensure!(
        std::env::var_os("ST_REQUIRE_GPU").is_none() || cuda,
        "CUDA unavailable"
    );
    let transcript = model.transcribe_audio(&samples, rate)?;
    let data = serde_json::json!({
        "text": transcript.text,
        "device": if cuda { "cuda" } else { "cpu" }
    });
    println!("ST_VOXTRAL {data}");
    Ok(())
}

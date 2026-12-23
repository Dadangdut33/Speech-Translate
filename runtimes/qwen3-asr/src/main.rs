use anyhow::{Context, Result};
use qwen3_asr::{AsrInference, TranscribeOptions};

// Official Qwen3-ASR checkpoints store the BPE vocabulary and merges separately.
// Assemble the tokenizer once, locally, before loading either checkpoint size.
fn prepare_tokenizer(root: &std::path::Path) -> Result<()> {
    use tokenizers::{
        AddedToken, Tokenizer, models::bpe::BPE, pre_tokenizers::byte_level::ByteLevel,
    };
    let file = root.join("tokenizer.json");
    if file.is_file() {
        return Ok(());
    }
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("tokenizer_config.json"))?)?;
    let mut tokens = config["added_tokens_decoder"]
        .as_object()
        .context("Missing special tokens")?
        .iter()
        .map(|(key, t)| {
            Ok((
                key.parse::<u32>()?,
                AddedToken::from(
                    t["content"].as_str().context("Missing token")?,
                    t["special"].as_bool().unwrap_or(false),
                ),
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    tokens.sort_by_key(|pair| pair.0);
    let bpe = BPE::from_file(
        root.join("vocab.json")
            .to_str()
            .context("Invalid model path")?,
        root.join("merges.txt")
            .to_str()
            .context("Invalid model path")?,
    )
    .build()
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut tokenizer = Tokenizer::new(bpe);
    tokenizer.with_pre_tokenizer(Some(ByteLevel::default().add_prefix_space(false)));
    tokenizer.with_decoder(Some(ByteLevel::default()));
    let entries = tokens
        .iter()
        .map(|(_, token)| token.clone())
        .collect::<Vec<_>>();
    tokenizer.add_tokens(&entries);
    for (id, token) in tokens {
        anyhow::ensure!(
            tokenizer.token_to_id(&token.content) == Some(id),
            "Unexpected Qwen token index"
        );
    }
    let temp = root.join(format!("tokenizer-{}.tmp", std::process::id()));
    tokenizer
        .save(&temp, false)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    std::fs::rename(&temp, &file)?;
    Ok(())
}

// qwen3-asr follows shard names from the model index. Keep all weights in
// the selected checkpoint directory, including for user-supplied repositories.
fn validate_shard_paths(root: &std::path::Path) -> Result<()> {
    let file = root.join("model.safetensors.index.json");
    if !file.try_exists()? {
        return Ok(());
    }
    let index: serde_json::Value = serde_json::from_slice(&std::fs::read(file)?)?;
    let shards = index["weight_map"]
        .as_object()
        .context("Missing Qwen weight map")?;
    anyhow::ensure!(!shards.is_empty(), "Empty Qwen weight map");
    for name in shards.values() {
        let name = name.as_str().context("Expected a shard name")?;
        anyhow::ensure!(
            !name.contains(['/', '\\', ':']) && name.ends_with(".safetensors"),
            "Qwen weight shards must be local .safetensors files"
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let model = args
        .next()
        .context("Missing local Qwen3-ASR model directory")?;
    let input = args.next().context("Missing input WAV")?;
    if input == "--prepare-tokenizer" {
        return prepare_tokenizer(std::path::Path::new(&model));
    }
    let language = args
        .next()
        .and_then(|s| s.into_string().ok())
        .filter(|s| s != "auto");
    let device = if args.any(|arg| arg == "--cpu") {
        candle_core::Device::Cpu
    } else {
        qwen3_asr::best_device()
    };
    anyhow::ensure!(
        std::env::var_os("ST_REQUIRE_GPU").is_none() || device.is_cuda() || device.is_metal(),
        "GPU unavailable"
    );
    let backend = if device.is_cuda() {
        "cuda"
    } else if device.is_metal() {
        "metal"
    } else {
        "cpu"
    };
    prepare_tokenizer(std::path::Path::new(&model))?;
    validate_shard_paths(std::path::Path::new(&model))?;
    let engine = AsrInference::load(std::path::Path::new(&model), device)?;
    let mut options = TranscribeOptions::default();
    if let Some(language) = language {
        options = options.with_language(language);
    }
    let result = engine.transcribe(input.to_str().context("Invalid WAV path")?, options)?;
    println!(
        "{}",
        serde_json::json!({"text": result.text, "device":backend, "language":result.language})
    );
    Ok(())
}

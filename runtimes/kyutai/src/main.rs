// Copyright (c) Kyutai, all rights reserved. See LICENSE-MIT.
// Model configuration and decoding adapted from delayed-streams-modeling
// 4c4f65e147df056adf3346290d64c7b9649b18c9/stt-rs/src/main.rs.
use anyhow::{Context, Result, ensure};
use candle::{Device, Tensor};
use moshi::asr::AsrMsg;
use std::{
    io::{self, Read, Write},
    path::Path,
};

const RATE: usize = 24_000;
const FRAME: usize = 1920;

#[derive(Debug, serde::Deserialize)]
struct SttConfig {
    audio_silence_prefix_seconds: f64,
    audio_delay_seconds: f64,
}

#[derive(Debug, serde::Deserialize)]
struct Config {
    mimi_name: String,
    tokenizer_name: String,
    card: usize,
    text_card: usize,
    dim: usize,
    n_q: usize,
    context: usize,
    max_period: f64,
    num_heads: usize,
    num_layers: usize,
    causal: bool,
    stt_config: SttConfig,
}

impl Config {
    fn model_config(&self) -> moshi::lm::Config {
        let lm_cfg = moshi::transformer::Config {
            d_model: self.dim,
            num_heads: self.num_heads,
            num_layers: self.num_layers,
            dim_feedforward: self.dim * 4,
            causal: self.causal,
            norm_first: true,
            bias_ff: false,
            bias_attn: false,
            layer_scale: None,
            context: self.context,
            max_period: self.max_period as usize,
            use_conv_block: false,
            use_conv_bias: true,
            cross_attention: None,
            gating: Some(candle_nn::Activation::Silu),
            norm: moshi::NormType::RmsNorm,
            positional_embedding: moshi::transformer::PositionalEmbedding::Rope,
            conv_layout: false,
            conv_kernel_size: 3,
            kv_repeat: 1,
            max_seq_len: 4096 * 4,
            shared_cross_attn: false,
        };
        moshi::lm::Config {
            transformer: lm_cfg,
            depformer: None,
            audio_vocab_size: self.card + 1,
            text_in_vocab_size: self.text_card + 1,
            text_out_vocab_size: self.text_card,
            audio_codebooks: self.n_q,
            conditioners: Default::default(),
            extra_heads: None,
        }
    }
}

struct Model {
    state: moshi::asr::State,
    tokenizer: sentencepiece::SentencePieceProcessor,
    prefix: usize,
    suffix: usize,
}

/// Consume only samples belonging to this window, leaving the next request header intact.
fn read_frame(
    input: &mut impl Read,
    start: usize,
    prefix: usize,
    samples: usize,
) -> io::Result<Vec<f32>> {
    let mut bytes = [0u8; FRAME * 4];
    let lo = prefix.saturating_sub(start).min(FRAME);
    let hi = (prefix + samples).saturating_sub(start).min(FRAME);
    input.read_exact(&mut bytes[lo * 4..hi * 4])?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect())
}

impl Model {
    fn load(dir: &Path, device: &Device) -> Result<Self> {
        let cfg: Config = serde_json::from_slice(&std::fs::read(dir.join("config.json"))?)?;
        for name in [&cfg.mimi_name, &cfg.tokenizer_name] {
            ensure!(
                Path::new(name).file_name() == Some(name.as_ref()),
                "Invalid checkpoint filename"
            );
        }
        let delay = cfg.stt_config.audio_delay_seconds;
        let prefix = cfg.stt_config.audio_silence_prefix_seconds;
        ensure!(
            (0.0..=10.0).contains(&delay) && (0.0..=10.0).contains(&prefix),
            "Invalid padding"
        );
        let tokenizer = sentencepiece::SentencePieceProcessor::open(dir.join(&cfg.tokenizer_name))?;
        // The parent only opens completed checkpoints. Tensors retain the
        // read-only mapping for the lifetime of this isolated worker.
        let weights = unsafe {
            candle_nn::VarBuilder::from_mmaped_safetensors(
                &[dir.join("model.safetensors")],
                device.bf16_default_to_f32(),
                device,
            )?
        };
        let lm = moshi::lm::LmModel::new(
            &cfg.model_config(),
            moshi::nn::MaybeQuantizedVarBuilder::Real(weights),
        )?;
        let mimi = moshi::mimi::load(
            dir.join(&cfg.mimi_name)
                .to_str()
                .context("Invalid Mimi path")?,
            Some(32),
            device,
        )?;
        Ok(Self {
            state: moshi::asr::State::new(1, (delay * 12.5) as usize, 0., mimi, lm)?,
            tokenizer,
            prefix: (prefix * RATE as f64) as usize,
            suffix: (delay * RATE as f64) as usize + RATE,
        })
    }

    // Each request is an independent capture window. Live previews may
    // overlap and the next request can come from a different audio source.
    fn decode(&mut self, input: &mut impl Read, samples: usize) -> Result<Vec<(String, u64, u64)>> {
        self.state.reset()?;
        let end = samples as u64 / 24;
        let time = |t: f64| {
            ((t * 1000.).round() as u64)
                .saturating_sub(self.prefix as u64 / 24)
                .min(end)
        };
        let mut words = vec![];
        let mut last = None;
        let mut finish = |last: &mut Option<(String, u64)>, stop: u64| {
            if let Some((word, start)) = last.take() {
                words.push((word, start.min(stop), stop));
            }
        };
        for start in (0..self.prefix + samples + self.suffix).step_by(FRAME) {
            let pcm = read_frame(input, start, self.prefix, samples)?;
            let tensor = Tensor::from_vec(pcm, (1, 1, FRAME), self.state.device())?;
            for msg in self
                .state
                .step_pcm(tensor, None, &().into(), |_, _, _| ())?
            {
                match msg {
                    AsrMsg::Word {
                        tokens, start_time, ..
                    } => {
                        let start = time(start_time);
                        finish(&mut last, start);
                        let text = self.tokenizer.decode_piece_ids(&tokens)?;
                        if !text.trim().is_empty() {
                            last = Some((text, start));
                        }
                    }
                    AsrMsg::EndWord { stop_time, .. } => finish(&mut last, time(stop_time)),
                    AsrMsg::Step { .. } => {}
                }
            }
        }
        finish(&mut last, end);
        Ok(words)
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().context("Expected device")?;
    let device = match mode.to_str() {
        Some("cpu") => Device::Cpu,
        #[cfg(feature = "cuda")]
        Some("cuda") => Device::new_cuda(0)?,
        #[cfg(feature = "metal")]
        Some("metal") => Device::new_metal(0)?,
        _ => anyhow::bail!("Unsupported device"),
    };
    let dir = args.next().context("Expected model folder or --probe")?;
    if dir == "--probe" {
        let x = Tensor::ones((2, 2), device.bf16_default_to_f32(), &device)?;
        let values = x
            .matmul(&x)?
            .to_dtype(candle::DType::F32)?
            .to_vec2::<f32>()?;
        ensure!(
            values == [[2.0, 2.0], [2.0, 2.0]],
            "Device computation failed"
        );
        return Ok(());
    }
    let mut model = Model::load(Path::new(&dir), &device)?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut size = [0; 4];
        if input.read(&mut size[..1])? == 0 {
            break;
        }
        input.read_exact(&mut size[1..])?;
        let words = model.decode(&mut input, u32::from_le_bytes(size) as usize)?;
        serde_json::to_writer(&mut output, &words)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_padding_preserves_the_following_request() -> Result<()> {
        let mut bytes = Vec::new();
        bytes.extend(0.5f32.to_le_bytes());
        bytes.extend((-0.5f32).to_le_bytes());
        bytes.extend(100u32.to_le_bytes());
        let mut input = &bytes[..];
        let first = read_frame(&mut input, 0, FRAME - 1, 2)?;
        let last = read_frame(&mut input, FRAME, FRAME - 1, 2)?;
        assert!(first[..FRAME - 1].iter().all(|x| *x == 0.));
        assert_eq!(first[FRAME - 1], 0.5);
        assert_eq!(last[0], -0.5);
        assert!(last[1..].iter().all(|x| *x == 0.));
        assert_eq!(input, 100u32.to_le_bytes());
        Ok(())
    }

    #[test]
    fn rejects_truncated_samples() {
        assert!(read_frame(&mut &b"abc"[..], 0, 0, 1).is_err());
    }
}

//! Split ONNX encoder/decoder inference. Never send offline requests to a web provider.
use super::local_languages::{code, nllb, source};
use ort::{
    session::{OutputSelector, RunOptions, Session},
    value::Tensor,
};
use st_core::{AppPaths, ComputeDevice, ModelSpec, NmtOfflineSettings, RuntimeResolutionMode};
use st_models::nmt::{self, M2M, NLLB};
use std::{path::PathBuf, sync::Mutex};
use tokenizers::Tokenizer;
use tokio_util::sync::CancellationToken;

static SESSION: Mutex<Option<Engine>> = Mutex::new(None);

pub(super) async fn translate(
    paths: &AppPaths,
    cfg: &NmtOfflineSettings,
    mode: RuntimeResolutionMode,
    texts: &[String],
    from: &str,
    to: &str,
    progress: Option<super::TranslationProgress>,
) -> Result<Vec<String>, String> {
    let dirs = paths.clone();
    let id = cfg.model_id.clone();
    let model = tokio::task::spawn_blocking(move || nmt::resolve(&dirs, &id))
        .await
        .map_err(error)?
        .ok_or("Select an available model in Settings → Translation → Offline NMT.")?;
    let dir = nmt::directory(&paths.models_dir, &model);
    let runtime = paths.runtimes_dir.clone();
    let cfg = cfg.clone();
    // An empty batch is a local warm-up. Loading both sessions needs no
    // source language, even with automatic source detection.
    let to = code(to);
    let from = if texts.is_empty() {
        String::new()
    } else {
        let from = if let Some((language, _)) = nmt::pair(&model)
            && (from == "auto" || from.is_empty())
        {
            language.to_owned()
        } else {
            source(from, texts)?
        };
        if let Some((a, b)) = nmt::pair(&model)
            && (from != a || to != b)
        {
            return Err(format!(
                "{} only translates {a} → {b}. Choose a matching pair or a multilingual model.",
                model.display_name
            ));
        }
        if from == to {
            return Ok(texts.to_vec());
        }
        from
    };
    let texts = texts.to_vec();
    let cancel = CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    tokio::task::spawn_blocking(move || {
        let gpu = !matches!(cfg.compute_device, ComputeDevice::Cpu | ComputeDevice::Auto);
        let (dll, _) = st_models::find_managed_onnx_dylib(&runtime, mode, gpu)
            .ok_or("Install ONNX Runtime in Settings → Translation → Offline NMT.")?;
        let mut cached = SESSION
            .lock()
            .map_err(|_| "Restart the app to reset ONNX translation.")?;
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        if let Some(name) = st_models::nmt::missing_file(&dir) {
            *cached = None;
            return Err(format!(
                "Missing {name}. Download the selected model in Settings → Translation → Offline NMT."
            ));
        }
        if cached
            .as_ref()
            .is_none_or(|s| s.dir != dir || s.gpu != gpu || s.dll != dll)
        {
            *cached = None;
            *cached = Some(Engine::load(dir, dll, gpu)?);
        }
        let engine = cached.as_mut().ok_or("Could not load the NMT model.")?;
        engine.last_used = std::time::Instant::now();
        texts
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let translated = engine.run(text, &model, &from, &to, &cfg, &cancel)?;
                if let Some(report) = &progress {
                    report(index + 1);
                }
                Ok(translated)
            })
            .collect()
    })
    .await
    .map_err(|e| format!("Offline translator stopped: {e}"))?
}

#[derive(serde::Deserialize)]
struct Config {
    decoder_start_token_id: u32,
    eos_token_id: u32,
    max_position_embeddings: usize,
}

struct Engine {
    dir: PathBuf,
    dll: PathBuf,
    gpu: bool,
    last_used: std::time::Instant,
    config: Config,
    tokenizer: Tokenizer,
    encoder: Session,
    decoder: Session,
}

fn error(e: impl std::fmt::Display) -> String {
    format!("Offline NMT: {e}")
}

impl Engine {
    fn load(dir: PathBuf, dll: PathBuf, gpu: bool) -> Result<Self, String> {
        let env = if gpu {
            st_models::onnx_gpu_environment(&dll)?
        } else {
            st_models::onnx_environment(&dll)?
        };
        let session = |name: &str| -> Result<Session, String> {
            let mut builder = Session::builder(&env).map_err(error)?;
            if gpu {
                #[cfg(target_os = "macos")]
                let ep = ort::ep::CoreML::default().build();
                #[cfg(not(target_os = "macos"))]
                let ep = ort::ep::CUDA::default().build();
                builder = builder
                    .with_execution_providers([ep.error_on_failure()])
                    .map_err(error)?;
            }
            builder
                .commit_from_file(nmt::graph_path(&dir, name))
                .map_err(error)
        };
        let config =
            serde_json::from_slice(&std::fs::read(dir.join("config.json")).map_err(error)?)
                .map_err(error)?;
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("tokenizer.json")).map_err(error)?)
                .map_err(error)?;
        normalize_tokenizer(&mut json);
        let tokenizer =
            Tokenizer::from_bytes(serde_json::to_vec(&json).map_err(error)?).map_err(error)?;
        let encoder = session("encoder_model_quantized.onnx")?;
        let decoder = session("decoder_model_quantized.onnx")?;
        Ok(Self {
            dir,
            dll,
            gpu,
            last_used: std::time::Instant::now(),
            config,
            tokenizer,
            encoder,
            decoder,
        })
    }

    fn language(&self, model: &ModelSpec, lang: &str) -> Result<u32, String> {
        let token = match nmt::template(model) {
            NLLB => nllb(lang)?.to_owned(),
            M2M => format!("__{}__", if lang == "zh-TW" { "zh" } else { lang }),
            _ => return Err("This model has a fixed language pair.".into()),
        };
        self.tokenizer
            .token_to_id(&token)
            .ok_or_else(|| format!("{} does not support {lang}.", model.display_name))
    }

    fn run(
        &mut self,
        text: &str,
        model: &ModelSpec,
        from: &str,
        to: &str,
        cfg: &NmtOfflineSettings,
        cancel: &CancellationToken,
    ) -> Result<String, String> {
        if text.trim().is_empty() {
            return Ok(String::new());
        }
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        let mut input = Vec::new();
        let mut start = vec![self.config.decoder_start_token_id];
        if nmt::pair(&model).is_none() {
            input.push(i64::from(self.language(model, from)?));
            start.push(self.language(model, to)?);
        }
        let encoded = self.tokenizer.encode(text, false).map_err(error)?;
        input.extend(encoded.get_ids().iter().copied().map(i64::from));
        input.push(i64::from(self.config.eos_token_id));
        let len = input.len();
        if len > self.config.max_position_embeddings {
            return Err(format!(
                "Input exceeds the {} token model limit. Split this text into shorter cues.",
                self.config.max_position_embeddings
            ));
        }
        let mask = Tensor::from_array(([1usize, len], vec![1i64; len])).map_err(error)?;
        let tokens = Tensor::from_array(([1usize, len], input)).map_err(error)?;
        let encoded = self
            .encoder
            .run(ort::inputs!["input_ids"=>tokens,"attention_mask"=>&mask])
            .map_err(error)?;
        let hidden = encoded
            .get("last_hidden_state")
            .ok_or("Missing encoder hidden state.")?;
        let options = RunOptions::new()
            .map_err(error)?
            .with_outputs(OutputSelector::no_default().with("logits"));
        let limit = (cfg.max_output_length.clamp(1, 1024) as usize).min(
            self.config
                .max_position_embeddings
                .saturating_sub(start.len()),
        );
        let offset = start.len();
        let eos = self.config.eos_token_id;
        let width = cfg.beam_size.clamp(1, 5) as usize;
        let mut beams = vec![(start, 0f32)];
        for _ in 0..limit {
            let mut next = vec![];
            for (ids, score) in beams {
                if cancel.is_cancelled() {
                    return Err("Cancelled".into());
                }
                if ids.len() > offset && ids.last() == Some(&eos) {
                    next.push((ids, score));
                    continue;
                }
                let tensor = Tensor::from_array((
                    [1usize, ids.len()],
                    ids.iter().copied().map(i64::from).collect::<Vec<_>>(),
                ))
                .map_err(error)?;
                let inputs = ort::inputs![
                    "input_ids" => tensor,
                    "encoder_attention_mask" => &mask,
                    "encoder_hidden_states" => hidden
                ];
                let outputs = self
                    .decoder
                    .run_with_options(inputs, &options)
                    .map_err(error)?;
                let (shape, logits) = outputs
                    .get("logits")
                    .ok_or("Missing decoder scores.")?
                    .try_extract_tensor::<f32>()
                    .map_err(error)?;
                let vocab = shape.last().copied().unwrap_or(0) as usize;
                if vocab == 0 || vocab > logits.len() {
                    return Err("Invalid decoder vocabulary.".into());
                }
                for (token, logp) in best_tokens(&logits[logits.len() - vocab..], width) {
                    let mut path = ids.clone();
                    path.push(token);
                    next.push((path, score + logp));
                }
            }
            next.sort_by(|a, b| b.1.total_cmp(&a.1));
            next.truncate(width);
            beams = next;
            if beams.iter().all(|(ids, _)| ids.last() == Some(&eos)) {
                break;
            }
        }
        let (ids, _) = beams.first().ok_or("No valid translation candidates.")?;
        let output = self.tokenizer.decode(&ids[offset..], true).map_err(error)?;
        if output.trim().is_empty() {
            return Err(
                "Model returned no text. Check the source language and language pair.".into(),
            );
        }
        Ok(output.trim().to_owned())
    }
}

// Scores from different prefixes must be comparable, so normalize over the full vocabulary.
fn best_tokens(logits: &[f32], width: usize) -> Vec<(u32, f32)> {
    let mut top: Vec<(u32, f32)> = Vec::with_capacity(width + 1);
    for (i, &value) in logits.iter().enumerate() {
        if !value.is_finite() || (top.len() == width && value <= top[width - 1].1) {
            continue;
        }
        let pos = top.partition_point(|&(_, v)| v > value);
        top.insert(pos, (i as u32, value));
        top.truncate(width);
    }
    if let Some(&(_, max)) = top.first() {
        let norm = max
            + logits
                .iter()
                .filter(|v| v.is_finite())
                .map(|v| (v - max).exp())
                .sum::<f32>()
                .ln();
        for (_, p) in &mut top {
            *p -= norm;
        }
    }
    top
}

#[test]
fn normalized_beam_scores() {
    let top = best_tokens(&[0., 2., 4.], 2);
    assert_eq!(top[0].0, 2);
    assert_eq!(top[1].0, 1);
    assert!(top[0].1 < 0. && top[0].1 > -0.15);
}
fn normalize_tokenizer(json: &mut serde_json::Value) {
    // Some Marian exports have a placeholder precompiled normalizer with no map.
    // The Rust tokenizer tries to deserialize that null as bytes and panics.
    if json["normalizer"]["type"] == "Precompiled"
        && json["normalizer"]["precompiled_charsmap"].is_null()
    {
        json["normalizer"] = serde_json::json!({"type":"NFKC"});
    }
    if json["model"]["type"] == "Unigram" && json["model"]["vocab"][1][0] == "<unk>" {
        json["model"]["unk_id"] = 1.into();
    }

    // The M2M export lists merges for pieces removed from its final vocabulary.
    // Only reachable merges are valid in the Rust BPE implementation.
    if json["model"]["type"] == "BPE"
        && let Some(model) = json["model"].as_object_mut()
        && let Some(mut merges) = model.remove("merges")
    {
        if let (Some(vocab), Some(items)) = (
            model.get("vocab").and_then(|v| v.as_object()),
            merges.as_array_mut(),
        ) {
            items.retain(|entry| {
                let Some((a, b)) = entry.as_str().and_then(|s| s.split_once(' ')) else {
                    return true;
                };
                vocab.contains_key(a)
                    && vocab.contains_key(b)
                    && vocab.contains_key(&format!("{a}{b}"))
            });
        }
        model.insert("merges".into(), merges);
    }
}

#[test]
fn repairs_exported_tokenizers_without_changing_token_ids() {
    let mut marian = serde_json::json!({"normalizer":{"type":"Precompiled","precompiled_charsmap":null},"model":{"type":"Unigram","vocab":[["</s>",0],["<unk>",0]],"unk_id":2}});
    normalize_tokenizer(&mut marian);
    assert_eq!(marian["normalizer"]["type"], "NFKC");
    assert_eq!(marian["model"]["unk_id"], 1);
    let mut bpe = serde_json::json!({"model":{"type":"BPE","merges":["a b","b c","b a"],"vocab":{"a":7,"b":2,"ab":14}}});
    normalize_tokenizer(&mut bpe);
    assert_eq!(bpe["model"]["merges"], serde_json::json!(["a b"]));
    assert_eq!(bpe["model"]["vocab"]["ab"], 14);
}

pub(super) fn unload_idle(timeout: std::time::Duration) {
    if let Ok(mut slot) = SESSION.try_lock()
        && slot
            .as_ref()
            .is_some_and(|s| s.last_used.elapsed() >= timeout)
    {
        *slot = None;
    }
}

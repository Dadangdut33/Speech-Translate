//! Reuse an isolated Sherpa ONNX recognizer when available, with the file CLI as fallback.
mod shared;
mod worker;
pub use worker::unload_idle_onnx;

use crate::{AsrError, AsrOutput, AsrRequest, Segment};
use st_core::{ModelRuntime, ModelSource, ModelSpec};
use st_models::{
    RuntimeAccelerator,
    sherpa::{self, Provider},
};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        // Unique per request. Windows also stages links to the selected runtime here.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn language_args(
    runtime: &ModelRuntime,
    lang: &str,
    translate: bool,
) -> Result<Vec<String>, AsrError> {
    if translate && *runtime != ModelRuntime::OnnxCanary {
        return Err(AsrError::Inference(
            "Choose a separate translator for this ONNX model.".into(),
        ));
    }
    let lang = if lang.is_empty() { "auto" } else { lang };
    Ok(match runtime {
        ModelRuntime::OnnxCanary => {
            if !matches!(lang, "en" | "es" | "de" | "fr") {
                return Err(AsrError::Inference(
                    "Select English, Spanish, German or French for Canary Flash.".into(),
                ));
            }
            let target = if translate { "en" } else { lang };
            vec![
                format!("--canary-src-lang={lang}"),
                format!("--canary-tgt-lang={target}"),
            ]
        }
        ModelRuntime::OnnxSenseVoice
            if matches!(lang, "en" | "zh" | "ja" | "ko" | "yue" | "auto") =>
        {
            vec![format!("--sense-voice-language={lang}")]
        }
        _ => Vec::new(),
    })
}

fn model_graphs(
    spec: &ModelSpec,
    model_dir: &Path,
) -> Result<Vec<(&'static str, String)>, AsrError> {
    match &spec.source {
        ModelSource::HuggingFace { files, .. } => sherpa::graphs(&spec.runtime, files),
        _ => sherpa::local_graphs(&spec.runtime, model_dir),
    }
    .map_err(AsrError::Inference)
}

/// Sherpa's file CLI exits after decoding. Prime the OS file cache without
/// paying for a throwaway GPU session, or holding a second copy of the model.
pub async fn prefetch(spec: &ModelSpec, model_dir: &Path) -> Result<(), AsrError> {
    use tokio::io::AsyncReadExt;
    let mut buffer = vec![0; 1024 * 1024];
    for (_, name) in model_graphs(spec, model_dir)? {
        let mut file = tokio::fs::File::open(model_dir.join(name)).await?;
        if !file.metadata().await?.is_file() {
            return Err(AsrError::ModelNotInstalled(spec.display_name.clone()));
        }
        while file.read(&mut buffer).await? != 0 {}
    }
    Ok(())
}

pub async fn transcribe_onnx_asr(
    spec: &ModelSpec,
    model_dir: &Path,
    pcm: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    let plan = Plan::new(spec, model_dir, req)?;
    let _permit = slot().await?;
    let duration = pcm.len() as u64 / 16;
    if !pcm.is_empty()
        && let Some(json) = plan.recognize(Some(pcm), req.idle_timeout).await?
    {
        return parse_output(&json, b"", plan.provider, req.time_offset_ms, duration);
    }
    plan.cli(req, pcm).await
}

pub async fn warm(
    spec: &ModelSpec,
    model_dir: &Path,
    req: &AsrRequest,
) -> Result<String, AsrError> {
    let plan = Plan::new(spec, model_dir, req)?;
    let _permit = slot().await?;
    if plan.recognize(None, req.idle_timeout).await?.is_some() {
        Ok(format!("ONNX recognizer ready · {}", plan.provider.label()))
    } else {
        prefetch(spec, model_dir).await?;
        Ok("ONNX files cached · CLI reloads per segment".into())
    }
}

async fn slot() -> Result<tokio::sync::SemaphorePermit<'static>, AsrError> {
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    SLOT.acquire()
        .await
        .map_err(|_| AsrError::Inference("ONNX runtime unavailable.".into()))
}

struct Plan {
    primary: PathBuf,
    decoder: PathBuf,
    provider: Provider,
    args: Vec<String>,
}
impl Plan {
    fn new(spec: &ModelSpec, model_dir: &Path, req: &AsrRequest) -> Result<Self, AsrError> {
        let root = req
            .runtime_dir
            .as_deref()
            .ok_or_else(|| AsrError::Inference("Missing runtime directory.".into()))?;
        let provider = Provider::selected(&req.params);
        let pack = provider.pack();
        let runtime = st_models::verify_runtime_pack(pack, root, req.runtime_mode, false, false);
        let primary = runtime.primary_file.ok_or_else(|| {
            AsrError::Inference(format!(
                "Set up {} under Settings → STT / ASR → ONNX.",
                pack.display_name()
            ))
        })?;
        let graphs = model_graphs(spec, model_dir)?;
        let mut args = language_args(
            &spec.runtime,
            &req.source_language,
            req.translate_to_english,
        )?;
        let dir = std::path::absolute(model_dir)?;
        for (role, file) in graphs {
            let path = dir.join(file);
            if !path.is_file() {
                return Err(AsrError::ModelNotInstalled(spec.display_name.clone()));
            }
            args.push(format!("--{role}={}", path.display()));
        }
        args.extend(crate::arguments::command(
            st_core::AsrBackendTab::OnnxLocal,
            Some(&spec.runtime),
            &req.params,
        )?);
        let primary = std::path::absolute(primary)?;
        let decoder = if provider.shared() {
            std::path::absolute(shared::decoder(root, req.runtime_mode)?)?
        } else {
            primary.clone()
        };
        Ok(Self {
            primary,
            decoder,
            provider,
            args,
        })
    }

    async fn recognize(
        &self,
        pcm: Option<&[f32]>,
        idle: Option<Duration>,
    ) -> Result<Option<Vec<u8>>, AsrError> {
        let mut args = self.args.clone();
        let backend = match self.provider {
            Provider::Cpu | Provider::SharedCpu => "cpu",
            Provider::Cuda12 | Provider::Cuda13 | Provider::SharedGpu => "cuda",
            // Keep provider-specific configuration on the upstream CLI.
            _ => {
                unload_idle_onnx();
                return Ok(None);
            }
        };
        args.push(format!("--provider={backend}"));
        tokio::time::timeout(
            Duration::from_secs(600),
            worker::run(
                self.provider,
                &self.decoder,
                self.provider.shared().then_some(self.primary.as_path()),
                &args,
                pcm,
                idle,
            ),
        )
        .await
        .map_err(|_| AsrError::Inference("Sherpa ONNX worker timed out.".into()))?
    }

    async fn cli(&self, req: &AsrRequest, pcm: &[f32]) -> Result<AsrOutput, AsrError> {
        let provider = self.provider;
        let pack = provider.pack();
        let root = req
            .runtime_dir
            .as_deref()
            .ok_or_else(|| AsrError::Inference("Missing runtime directory.".into()))?;
        let primary = &self.primary;
        let scratch = std::path::absolute(root)?
            .join("sherpa")
            .join("scratch")
            .join(uuid::Uuid::new_v4().to_string());
        tokio::fs::create_dir_all(&scratch).await?;
        let scratch = Scratch(scratch);
        let mut cmd = if provider.shared() {
            shared::command(root, req.runtime_mode, provider, primary, &scratch.0).await?
        } else {
            Command::new(std::path::absolute(primary)?)
        };
        cmd.kill_on_drop(true).stdin(Stdio::null()).args(&self.args);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let backend = match provider {
            Provider::Cpu | Provider::SharedCpu => "cpu",
            Provider::CoreMl => "coreml",
            Provider::Cuda12 | Provider::Cuda13 | Provider::SharedGpu => "cuda",
            Provider::DirectMl => "directml",
            Provider::OpenVino => {
                tokio::fs::write(scratch.0.join("provider.conf"), b"device_type=GPU\n").await?;
                "openvino:provider.conf"
            }
        };
        tokio::fs::write(
            scratch.0.join("input.wav"),
            super::cloud::encode_pcm_to_wav_bytes(pcm)?,
        )
        .await?;
        cmd.current_dir(&scratch.0)
            .arg(format!("--provider={backend}"))
            .arg("input.wav");
        let output = tokio::time::timeout(Duration::from_secs(600), cmd.output())
            .await
            .map_err(|_| AsrError::Inference("Sherpa ONNX timed out.".into()))??;
        if provider.shared() && !output.status.success() {
            let detail = if String::from_utf8_lossy(&output.stderr)
                .contains("requested API version")
            {
                "The decoder requires a newer ONNX Runtime. Update the selected runtime pack."
            } else if provider == Provider::SharedGpu {
                "Repair ONNX Runtime (GPU) to restore its CUDA libraries and check the NVIDIA driver."
            } else {
                "Check the model files and repair ONNX Runtime (CPU)."
            };
            return Err(AsrError::Inference(format!(
                "{} exited with {}. {detail}",
                pack.display_name(),
                output.status
            )));
        }
        if !output.status.success() {
            return Err(AsrError::Inference(format!(
                "{} exited with {}. Check the model files and provider dependencies or try CPU.",
                pack.display_name(),
                output.status
            )));
        }
        parse_output(
            &output.stdout,
            &output.stderr,
            provider,
            req.time_offset_ms,
            pcm.len() as u64 / 16,
        )
    }
}
fn check_provider(stderr: &[u8], provider: Provider) -> Result<(), AsrError> {
    let diagnostic = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    if !provider.cpu()
        && (diagnostic.contains("fallback to cpu")
            || diagnostic.contains("falling back to cpu")
            || diagnostic.contains("fall back to cpu")
            || diagnostic.contains("unknown provider")
            || diagnostic.contains("failed to load library onnxruntime_providers_cuda"))
    {
        let hint = match provider {
            Provider::Cuda12 | Provider::Cuda13 => {
                "Check the NVIDIA driver, matching CUDA runtime, cuBLAS, cuFFT and cuDNN 9."
            }
            Provider::SharedGpu => "Repair ONNX Runtime (GPU) and check the NVIDIA driver.",
            Provider::DirectMl => "Import a DirectML-enabled Sherpa ONNX build.",
            Provider::OpenVino => {
                "Check the Intel GPU driver and import a build with the OpenVINO provider."
            }
            _ => "Check the installed provider and model.",
        };
        return Err(AsrError::Inference(format!(
            "Sherpa ONNX could not enable {}. {hint} You can also select CPU.",
            provider.label()
        )));
    }
    Ok(())
}

fn parse_output(
    stdout: &[u8],
    stderr: &[u8],
    provider: Provider,
    offset: u64,
    duration: u64,
) -> Result<AsrOutput, AsrError> {
    #[derive(serde::Deserialize)]
    struct ResultLine {
        text: String,
        #[serde(default)]
        lang: String,
    }
    check_provider(stderr, provider)?;
    let line: ResultLine = serde_json::from_slice(stdout)
        .map_err(|_| AsrError::Inference("Sherpa ONNX returned an invalid transcript.".into()))?;
    let text = line.text.trim();
    let lang = line.lang.trim_matches(['<', '|', '>', ' ']);
    Ok(AsrOutput {
        segments: if text.is_empty() {
            vec![]
        } else {
            vec![Segment::new(
                offset,
                offset.saturating_add(duration),
                text.to_owned(),
            )]
        },
        detected_language: (!lang.is_empty()).then(|| lang.to_owned()),
        accelerator: if provider.cpu() {
            RuntimeAccelerator::Cpu
        } else {
            RuntimeAccelerator::GpuRequested
        },
        inference_ms: 0,
        audio_duration_ms: duration,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_silence_language_offsets_and_gpu_fallback() {
        let json = br#"{"text":" hello ","lang":"<|en|>"}"#;
        let out = parse_output(json, b"", Provider::Cpu, 500, 700).unwrap();
        assert_eq!(out.detected_language.as_deref(), Some("en"));
        let s = &out.segments[0];
        assert_eq!(
            (s.start_ms, s.end_ms, s.text.as_str()),
            (500, 1200, "hello")
        );
        assert!(
            parse_output(br#"{"text":""}"#, b"", Provider::Cpu, 0, 12)
                .unwrap()
                .segments
                .is_empty()
        );
        assert!(parse_output(json, b"Fallback to cpu!", Provider::DirectMl, 0, 100).is_err());
        assert!(parse_output(b"invalid", b"", Provider::Cuda12, 0, 100).is_err());
        assert_eq!(
            parse_output(json, b"", Provider::SharedCpu, 0, 100)
                .unwrap()
                .accelerator,
            RuntimeAccelerator::Cpu
        );
        assert!(parse_output(json, b"Fall back to CPU", Provider::SharedGpu, 0, 100).is_err());
    }
    #[test]
    fn canary_requires_language_and_translates_to_english() {
        let model = ModelRuntime::OnnxCanary;
        assert!(language_args(&model, "auto", false).is_err());
        assert_eq!(
            language_args(&model, "es", true).unwrap(),
            ["--canary-src-lang=es", "--canary-tgt-lang=en"]
        );
    }
}

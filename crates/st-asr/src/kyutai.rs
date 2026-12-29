//! One persistent worker for consecutive capture windows. The Rust recognizer
//! semaphore serializes mic, loopback and batch requests.
use super::{AsrError, AsrOutput, AsrRequest, Segment};
use st_core::{ComputeDevice, Word};
use st_models::{
    RuntimeAccelerator as Device,
    kyutai::{self, Availability},
};
use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
    sync::Mutex,
};

type TimedTokens = Vec<(String, u64, u64)>;

struct Session {
    dir: PathBuf,
    root: PathBuf,
    device: Device,
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    idle: Option<tokio::task::JoinHandle<()>>,
}

static SESSION: Mutex<Option<Session>> = Mutex::const_new(None);

// Performance controls must never wait on an in-flight decode.
pub fn kyutai_is_idle() -> bool {
    SESSION.try_lock().is_ok_and(|slot| slot.is_some())
}

pub fn is_kyutai_model_warm(dir: &Path, root: &Path, device: &ComputeDevice) -> bool {
    let want = match device {
        ComputeDevice::Cpu => Device::Cpu,
        ComputeDevice::Gpu if kyutai::METAL_PLATFORM => Device::Metal,
        ComputeDevice::Gpu => Device::Cuda,
        _ => return false,
    };
    SESSION.try_lock().is_ok_and(|mut slot| {
        slot.as_mut().is_some_and(|s| {
            s.dir == dir
                && s.root == root
                && s.device == want
                && matches!(s.child.try_wait(), Ok(None))
        })
    })
}

pub async fn warm_kyutai_worker(
    dir: &Path,
    root: &Path,
    device: ComputeDevice,
    idle_timeout: Option<Duration>,
) -> Result<String, AsrError> {
    let dev = match device {
        ComputeDevice::Cpu => Device::Cpu,
        ComputeDevice::Gpu if !Availability::inspect(root).gpu_ready => {
            return Err(AsrError::Inference(
                "Kyutai GPU support is unavailable. Check Settings → STT / ASR → Kyutai or select CPU.".into(),
            ));
        }
        ComputeDevice::Gpu if kyutai::METAL_PLATFORM => Device::Metal,
        ComputeDevice::Gpu => Device::Cuda,
        _ => return Err(AsrError::Inference("Select CPU or GPU for Kyutai.".into())),
    };
    let mut slot = SESSION.lock().await;
    if let Some(s) = slot.as_mut()
        && s.dir == dir
        && s.root == root
        && s.device == dev
        && matches!(s.child.try_wait(), Ok(None))
    {
        s.reset_idle(idle_timeout);
        return Ok(dev.label().to_string());
    }
    let mut prev = slot.take();
    if let Some(task) = prev.as_mut().and_then(|s| s.idle.take()) {
        task.abort();
    }
    drop(prev);
    let mut session = Session::start(dir, root, dev.clone()).map_err(|err| {
        AsrError::Inference(format!("Kyutai {} warm-up failed ({err}).", dev.label()))
    })?;
    // Spawning the worker doesn't mean the model loaded. Each request resets
    // decoder state. A zero-length window exercises the padded decode and
    // only a completed response can put this process into the warm slot.
    tokio::time::timeout(Duration::from_secs(120), session.decode(&[]))
        .await
        .map_err(|_| AsrError::Inference("Kyutai warm-up timed out.".into()))?
        .map_err(|err| {
            AsrError::Inference(format!("Kyutai {} warm-up failed ({err}).", dev.label()))
        })?;
    session.reset_idle(idle_timeout);
    *slot = Some(session);
    Ok(dev.label().to_string())
}

pub fn unload_idle_kyutai() -> bool {
    if let Ok(mut slot) = SESSION.try_lock()
        && let Some(mut session) = slot.take()
    {
        if let Some(task) = session.idle.take() {
            task.abort();
        }
        return true;
    }
    false
}

/// Serialize removal with recognition and release Windows DLL handles first.
pub async fn remove_kyutai_cuda(root: &Path) -> io::Result<()> {
    let mut slot = SESSION
        .try_lock()
        .map_err(|_| io::Error::other("Kyutai is transcribing. Try again when it finishes."))?;
    if slot
        .as_ref()
        .is_some_and(|s| s.root == root && s.device == Device::Cuda)
        && let Some(mut session) = slot.take()
    {
        if let Some(idle) = session.idle.take() {
            idle.abort();
        }
        session.child.kill().await?;
    }
    kyutai::uninstall(root).await
}

impl Session {
    fn reset_idle(&mut self, timeout: Option<Duration>) {
        if let Some(task) = self.idle.take() {
            task.abort();
        }
        self.idle = timeout.map(|duration| {
            tokio::spawn(async move {
                tokio::time::sleep(duration).await;
                SESSION.lock().await.take();
            })
        });
    }

    fn start(dir: &Path, root: &Path, device: Device) -> io::Result<Self> {
        let mut child = kyutai::command(&device, &kyutai::cuda_dir(root))?
            .arg(dir.canonicalize()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("Missing worker input"))?;
        let output = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("Missing worker output"))?,
        );
        Ok(Self {
            dir: dir.into(),
            root: root.into(),
            device,
            child,
            input,
            output,
            idle: None,
        })
    }

    async fn decode(&mut self, pcm: &[f32]) -> io::Result<TimedTokens> {
        let samples = st_audio::capture::linear_resample(pcm, 16_000, 24_000);
        let count = u32::try_from(samples.len()).map_err(io::Error::other)?;
        self.input.write_all(&count.to_le_bytes()).await?;
        for chunk in samples.chunks(16_384) {
            let bytes: Vec<u8> = chunk.iter().flat_map(|x| x.to_le_bytes()).collect();
            self.input.write_all(&bytes).await?;
        }
        self.input.flush().await?;
        let mut line = String::new();
        if self.output.read_line(&mut line).await? == 0 {
            return Err(io::Error::other(format!(
                "Worker exited with {}",
                self.child.wait().await?
            )));
        }
        serde_json::from_str(&line).map_err(io::Error::other)
    }
}

async fn run(
    dir: &Path,
    root: &Path,
    device: Device,
    pcm: &[f32],
    timeout: Option<Duration>,
) -> io::Result<TimedTokens> {
    let mut slot = SESSION.lock().await;
    // A cancelled or failed exchange drops the child. Never reuse a partial response.
    let mut cached = slot.take();
    if let Some(task) = cached.as_mut().and_then(|s| s.idle.take()) {
        task.abort()
    }
    let mut session = match cached {
        Some(mut s) if s.dir == dir && s.root == root && s.device == device => {
            if s.child.try_wait()?.is_none() {
                s
            } else {
                Session::start(dir, root, device)?
            }
        }
        other => {
            drop(other);
            Session::start(dir, root, device)?
        }
    };
    let words = tokio::time::timeout(Duration::from_secs(600), session.decode(pcm)).await??;
    session.reset_idle(timeout);
    *slot = Some(session);
    Ok(words)
}

pub(super) async fn recognize(
    dir: &Path,
    root: &Path,
    pcm: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    let device = match req.params.device {
        ComputeDevice::Cpu => Device::Cpu,
        ComputeDevice::Gpu if !Availability::inspect(root).gpu_ready => {
            return Err(AsrError::Inference(
                "Kyutai GPU support is unavailable. Check Settings → STT / ASR → Kyutai or select CPU.".into()
            ));
        }
        ComputeDevice::Gpu if kyutai::METAL_PLATFORM => Device::Metal,
        ComputeDevice::Gpu => Device::Cuda,
        _ => return Err(AsrError::Inference("Select CPU or GPU for Kyutai.".into())),
    };
    let result = run(dir, root, device.clone(), pcm, req.idle_timeout).await;
    let tokens = result.map_err(|err| {
        AsrError::Inference(format!(
            "Kyutai {} failed ({err}). Check the bundled worker, model files and available memory.",
            device.label()
        ))
    })?;
    Ok(output(
        tokens,
        device,
        req.time_offset_ms,
        pcm.len() as u64 / 16,
        req.params.word_timestamps,
    ))
}

fn output(
    tokens: TimedTokens,
    device: Device,
    offset: u64,
    duration: u64,
    timestamps: bool,
) -> AsrOutput {
    let mut segments = Vec::new();
    if !tokens.is_empty() {
        let text = tokens
            .iter()
            .map(|(s, _, _)| s.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let mut segment = Segment::new(offset, offset.saturating_add(duration), text);
        if timestamps {
            segment.words = tokens
                .into_iter()
                .map(|(word, start, end)| Word {
                    word,
                    start_ms: offset.saturating_add(start.min(duration)),
                    end_ms: offset.saturating_add(end.max(start).min(duration)),
                    probability: 1.,
                    speaker_id: None,
                })
                .collect();
        }
        segments.push(segment);
    }
    AsrOutput {
        segments,
        accelerator: device,
        detected_language: None,
        inference_ms: 0,
        audio_duration_ms: duration,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_and_offsets_model_times() {
        let tokens = vec![("bonjour".into(), 10, 50), ("Paris".into(), 60, 120)];
        let result = output(tokens.clone(), Device::Metal, 300, 100, true);
        assert_eq!(result.segments[0].text, "bonjour Paris");
        assert_eq!(result.segments[0].words[0].start_ms, 310);
        assert_eq!(result.segments[0].words[1].end_ms, 400);
        assert_eq!(result.accelerator, Device::Metal);
        assert!(
            output(tokens, Device::Cpu, 0, 100, false).segments[0]
                .words
                .is_empty()
        );
        assert!(
            output(vec![], Device::Cuda, 0, 100, true)
                .segments
                .is_empty()
        );
    }
}

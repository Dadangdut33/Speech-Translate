//! One isolated Sherpa recognizer. An in-flight request owns its process, so
//! cancelling a partial can never hand its unread reply to the next chunk.
use super::{AsrError, Command, Path, PathBuf, Provider, Stdio, shared};
use std::time::{Duration, Instant, SystemTime};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStderr, ChildStdin},
    sync::Mutex,
};

#[derive(Clone, PartialEq)]
struct Key {
    api: PathBuf,
    ort: PathBuf,
    args: Vec<String>,
    modified: Vec<Option<SystemTime>>,
    provider: Provider,
}

struct Session {
    key: Key,
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStderr>,
    idle: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = self.idle.take() {
            task.abort();
        }
    }
}

#[derive(Default)]
struct Cache {
    session: Option<Session>,
    // An older or CLI-only pack must not incur a failing startup every chunk.
    incompatible: Option<Key>,
}

static CACHE: Mutex<Cache> = Mutex::const_new(Cache {
    session: None,
    incompatible: None,
});

pub fn unload_idle_onnx() -> bool {
    CACHE
        .try_lock()
        .is_ok_and(|mut c| c.session.take().is_some())
}

fn find_lib(decoder: &Path, name: &str) -> Option<PathBuf> {
    let bin = decoder.parent()?;
    let file = format!(
        "{}{name}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    [bin.join(&file), bin.parent()?.join("lib").join(&file)]
        .into_iter()
        .find(|p| p.is_file())
}

fn worker_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let worker = exe.with_file_name(format!("st-worker{}", std::env::consts::EXE_SUFFIX));
    worker.is_file().then_some(worker)
}

fn failed(reason: &str) -> AsrError {
    AsrError::Inference(format!("ONNX worker: {reason}"))
}

impl Session {
    async fn start(worker: &Path, key: Key) -> Result<Self, AsrError> {
        let dir = key
            .ort
            .parent()
            .ok_or_else(|| failed("Missing ONNX folder"))?;
        let mut cmd = Command::new(worker);
        cmd.arg("--sherpa-api")
            .arg(&key.api)
            .arg("--runtime-dir")
            .arg(&key.ort)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .stdout(Stdio::null())
            .kill_on_drop(true);
        shared::search_path(&mut cmd, dir)?;
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut process = cmd.spawn()?;
        let input = process
            .stdin
            .take()
            .ok_or_else(|| failed("Missing input pipe"))?;
        let output = BufReader::new(
            process
                .stderr
                .take()
                .ok_or_else(|| failed("Missing output pipe"))?,
        );
        let mut session = Self {
            process,
            input,
            output,
            key,
            idle: None,
        };
        let mut data = serde_json::to_vec(&session.key.args)
            .map_err(|_| failed("Invalid recognizer options"))?;
        data.push(b'\n');
        session.input.write_all(&data).await?;
        session.read_marker(b"ST-READY").await?;
        Ok(session)
    }

    async fn read_marker(&mut self, marker: &[u8]) -> Result<Vec<u8>, AsrError> {
        let mut line = Vec::new();
        loop {
            line.clear();
            if self.output.read_until(b'\n', &mut line).await? == 0 {
                return Err(failed("The speech decoder exited unexpectedly."));
            }
            if let Some(result) = line.strip_prefix(marker) {
                return Ok(result.to_vec());
            }
            if let Some(err) = line.strip_prefix(b"ST-ERROR ") {
                return Err(failed(String::from_utf8_lossy(err).trim()));
            }
            // Never log unfiltered library diagnostics (model paths, speech).
            super::check_provider(&line, self.key.provider)?;
        }
    }

    async fn decode(&mut self, pcm: &[f32]) -> Result<Vec<u8>, AsrError> {
        let count = u32::try_from(pcm.len()).map_err(|_| failed("Audio segment is too large"))?;
        self.input.write_all(&count.to_le_bytes()).await?;
        // Native endian frames on an inherited pipe. No WAV files or quantization.
        let mut data = Vec::with_capacity(pcm.len() * 4);
        for sample in pcm {
            data.extend_from_slice(&sample.to_ne_bytes());
        }
        self.input.write_all(&data).await?;
        self.read_marker(b"ST-RESULT ").await
    }

    fn schedule_unload(&mut self, timeout: Option<Duration>) {
        self.idle = timeout.map(|t| {
            tokio::spawn(async move {
                tokio::time::sleep(t).await;
                let mut cache = CACHE.lock().await;
                // A reset aborts this task, including when waiting on the mutex.
                cache.session.take();
            })
        });
    }
}

/// None requests the existing CLI path, including for custom builds that
/// only supply an executable. A missing PCM frame means warmup.
pub(super) async fn run(
    provider: Provider,
    decoder: &Path,
    library: Option<&Path>,
    args: &[String],
    pcm: Option<&[f32]>,
    idle: Option<Duration>,
) -> Result<Option<Vec<u8>>, AsrError> {
    let mut cache = CACHE.lock().await;
    let Some(exe) = worker_exe() else {
        return Ok(None);
    };
    let Some(api) = find_lib(decoder, "sherpa-onnx-c-api") else {
        cache.session.take();
        return Ok(None);
    };
    let Some(ort) = library
        .map(Path::to_owned)
        .or_else(|| find_lib(decoder, "onnxruntime"))
    else {
        cache.session.take();
        return Ok(None);
    };
    let modified = [api.as_path(), ort.as_path(), exe.as_path()]
        .into_iter()
        .chain(
            args.iter()
                .filter_map(|a| a.split_once('=').map(|(_, v)| Path::new(v)))
                .filter(|p| p.is_absolute()),
        )
        .map(|p| p.metadata().and_then(|m| m.modified()).ok())
        .collect();
    let key = Key {
        api,
        ort,
        args: args.to_owned(),
        modified,
        provider,
    };
    if cache.incompatible.as_ref() == Some(&key) {
        return Ok(None);
    }
    let mut session = cache.session.take();
    if let Some(old) = &mut session {
        if let Some(task) = old.idle.take() {
            task.abort();
        }
        if old.key != key || old.process.try_wait()?.is_some() {
            session = None;
        }
    }
    let mut session = match session {
        Some(s) => s,
        None => {
            let start = Instant::now();
            let new_key = key.clone();
            match Session::start(&exe, new_key).await {
                Ok(session) => {
                    tracing::info!(
                        ?provider,
                        init_ms = start.elapsed().as_millis() as u64,
                        "Loaded persistent ONNX recognizer"
                    );
                    cache.incompatible = None;
                    session
                }
                Err(e) => {
                    tracing::warn!(
                        ?provider,
                        "Persistent speech decoder unavailable ({e}). Using the per-segment Sherpa CLI."
                    );
                    cache.incompatible = Some(key);
                    return Ok(None);
                }
            }
        }
    };
    let result = if let Some(samples) = pcm {
        let start = Instant::now();
        let result = session.decode(samples).await?;
        tracing::debug!(
            ?provider,
            decode_ms = start.elapsed().as_millis() as u64,
            audio_ms = samples.len() / 16,
            "ONNX recognition"
        );
        result
    } else {
        Vec::new()
    };
    session.schedule_unload(idle);
    cache.session = Some(session);
    Ok(Some(result))
}

use crate::{AsrError, AsrOutput, AsrRequest};
use st_core::Segment;
use st_models::RuntimeAccelerator;
use std::path::Path;

#[cfg(not(feature = "whisper-cpp"))]
mod warm_server {
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::Ordering;
    use std::sync::{LazyLock, Mutex};
    use std::time::{Duration, Instant};

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ServerKey {
        pub server_exe: PathBuf,
        pub model_path: PathBuf,
        pub prefer_gpu: bool,
        pub startup: Vec<String>,
    }

    pub struct ManagedServer {
        pub key: ServerKey,
        pub port: u16,
        pub dev_label: String,
        child: Child,
    }

    impl Drop for ManagedServer {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    // Hold the lease until the HTTP response has been consumed. Otherwise a
    // concurrent warm-up or model switch can kill the server under /inference.
    static SERVER_USE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    static WARM_SERVER: Mutex<Option<ManagedServer>> = Mutex::new(None);
    static STOP_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    pub struct ServerLease {
        _guard: tokio::sync::MutexGuard<'static, ()>,
        port: u16,
        pub label: String,
    }

    static HTTP_CLIENT: LazyLock<Result<reqwest::Client, reqwest::Error>> = LazyLock::new(|| {
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(90))
            .build()
    });

    fn local_client() -> Result<&'static reqwest::Client, String> {
        HTTP_CLIENT.as_ref().map_err(|e| e.to_string())
    }

    fn pick_free_port() -> Result<u16, String> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        Ok(port)
    }

    pub fn stop() {
        let server = {
            let mut guard = WARM_SERVER.lock().unwrap_or_else(|p| p.into_inner());
            STOP_GENERATION.fetch_add(1, Ordering::SeqCst);
            guard.take()
        };
        drop(server);
    }

    pub fn is_warm(model_path: &Path, prefer_gpu: bool, startup: &[String]) -> bool {
        let mut guard = WARM_SERVER.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ref mut existing) = *guard {
            if existing.key.model_path == model_path
                && existing.key.prefer_gpu == prefer_gpu
                && existing.key.startup == startup
                && existing.child.try_wait().ok().flatten().is_none()
            {
                return true;
            }
        }
        false
    }

    pub async fn ensure_running(
        server_exe: &Path,
        model_path: &Path,
        dev_label: &str,
        prefer_gpu: bool,
        startup: &[String],
    ) -> Result<ServerLease, String> {
        let key = ServerKey {
            server_exe: server_exe.to_path_buf(),
            model_path: model_path.to_path_buf(),
            prefer_gpu,
            startup: startup.to_vec(),
        };
        acquire(key, dev_label, |port| {
            let mut cmd = Command::new(server_exe);
            cmd.arg("-m")
                .arg(model_path)
                .arg("--host")
                .arg("127.0.0.1")
                .arg("--port")
                .arg(port.to_string())
                .arg("--inference-path")
                .arg("/inference")
                .arg("-l")
                .arg("auto")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Some(parent) = server_exe.parent() {
                cmd.current_dir(parent);
            }
            if !prefer_gpu {
                cmd.arg("-ng");
            }
            cmd.args(startup);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            cmd.spawn()
        })
        .await
    }

    async fn acquire(
        key: ServerKey,
        dev_label: &str,
        spawn: impl FnOnce(u16) -> std::io::Result<Child>,
    ) -> Result<ServerLease, String> {
        let generation = STOP_GENERATION.load(Ordering::SeqCst);
        let lease = SERVER_USE.lock().await;
        if generation != STOP_GENERATION.load(Ordering::SeqCst) {
            return Err("Whisper server stopped".into());
        }
        let previous = {
            let mut guard = WARM_SERVER.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(srv) = guard.as_mut()
                && srv.key == key
                && matches!(srv.child.try_wait(), Ok(None))
            {
                return Ok(ServerLease {
                    _guard: lease,
                    port: srv.port,
                    label: srv.dev_label.clone(),
                });
            }
            guard.take()
        };
        drop(previous);
        let probe = local_client()?;
        let port = pick_free_port()?;
        let child = spawn(port).map_err(|e| format!("Failed to spawn whisper-server: {e}"))?;

        // Own the child before the first await so cancellation cannot orphan it.
        let mut server = ManagedServer {
            key,
            port,
            dev_label: dev_label.to_owned(),
            child,
        };
        let health_url = format!("http://127.0.0.1:{port}/");
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if generation != STOP_GENERATION.load(Ordering::SeqCst) {
                return Err("Whisper server stopped".into());
            }
            if let Some(status) = server.child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("whisper-server exited early with {status}"));
            }
            if probe
                .get(&health_url)
                .timeout(Duration::from_millis(1500))
                .send()
                .await
                .is_ok_and(|response| response.status().is_success())
            {
                let mut guard = WARM_SERVER.lock().unwrap_or_else(|p| p.into_inner());
                if generation != STOP_GENERATION.load(Ordering::SeqCst) {
                    return Err("Whisper server stopped".into());
                }
                *guard = Some(server);
                return Ok(ServerLease {
                    _guard: lease,
                    port,
                    label: dev_label.to_owned(),
                });
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        Err("Timed out waiting for whisper-server to load model".into())
    }

    pub async fn infer_wav(
        server: &ServerLease,
        wav_bytes: Vec<u8>,
        language: &str,
        translate: bool,
        fields: &[(String, String)],
    ) -> Result<serde_json::Value, String> {
        let part = reqwest::multipart::Part::bytes(wav_bytes)
            .file_name("chunk.wav")
            .mime_str("audio/wav")
            .map_err(|e| e.to_string())?;
        let mut form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("response_format", "verbose_json")
            .text(
                "language",
                if language.trim().is_empty() {
                    "auto".to_string()
                } else {
                    language.trim().to_string()
                },
            )
            .text("translate", if translate { "true" } else { "false" });
        for (name, value) in fields {
            form = form.text(name.clone(), value.clone());
        }
        let url = format!("http://127.0.0.1:{}/inference", server.port);
        let resp = local_client()?
            .post(&url)
            .multipart(form)
            .send()
            .await
            .map_err(|e| {
                let reason = if e.is_timeout() {
                    "timed out"
                } else if e.is_connect() {
                    "connection failed"
                } else {
                    "request interrupted"
                };
                format!("whisper-server {reason}: {e}")
            })?;
        if !resp.status().is_success() {
            let code = resp.status();
            return Err(format!("whisper-server HTTP {code}"));
        }
        resp.json::<serde_json::Value>()
            .await
            .map_err(|e| format!("Invalid whisper-server JSON: {e}"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::{BufRead, BufReader, Read, Write};

        // Run the test executable itself as a short-lived local HTTP fixture.
        // It has no model, user data, or external network dependencies.
        fn mock_whisper_process(port: u16) {
            let mut listener = None;
            for _ in 0..10 {
                match std::net::TcpListener::bind(("127.0.0.1", port)) {
                    Ok(l) => {
                        listener = Some(l);
                        break;
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(25)),
                }
            }
            let Some(listener) = listener else {
                // Transient Windows CI port contention: exit with a distinct code so the test can retry.
                std::process::exit(99);
            };
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                let mut reader = BufReader::new(&stream);
                let mut request = String::new();
                if reader.read_line(&mut request).unwrap_or(0) == 0 {
                    continue;
                }
                let mut length = 0usize;
                let mut headers_ok = true;
                for line in reader.by_ref().lines() {
                    let Ok(line) = line else {
                        headers_ok = false;
                        break;
                    };
                    let lower = line.to_ascii_lowercase();
                    if lower.is_empty() {
                        break;
                    }
                    if let Some(n) = lower.strip_prefix("content-length:") {
                        if let Ok(parsed) = n.trim().parse::<usize>() {
                            length = parsed;
                        }
                    }
                }
                if !headers_ok {
                    continue;
                }
                let mut payload = vec![0; length];
                if length > 0 && reader.read_exact(&mut payload).is_err() {
                    continue;
                }
                let body = if request.starts_with("POST /inference ") {
                    let payload = String::from_utf8_lossy(&payload);
                    assert!(payload.contains("name=\"beam_size\"\r\n\r\n2"));
                    assert!(payload.contains("name=\"prompt\"\r\n\r\nNew York"));
                    r#"{"text":"hello"}"#
                } else {
                    "ready"
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.flush();
            }
        }

        #[tokio::test]
        async fn warmup_and_first_utterance_share_one_process() {
            if let Ok(port) = std::env::var("ST_TEST_WHISPER_PORT") {
                mock_whisper_process(port.parse().unwrap());
                return;
            }
            struct Cleanup;
            impl Drop for Cleanup {
                fn drop(&mut self) {
                    stop();
                }
            }
            let _cleanup = Cleanup;
            let exe = std::env::current_exe().unwrap();
            let key = ServerKey {
                server_exe: exe.clone(),
                model_path: "test-model".into(),
                prefer_gpu: false,
                startup: vec!["--threads".into(), "1".into()],
            };
            let warmup = async {
                let mut last_err = String::new();
                for _ in 0..3 {
                    match acquire(key.clone(), "CPU", |port| {
                        Command::new(&exe)
                            .args([
                                "--exact",
                                "whisper_cpp::warm_server::tests::warmup_and_first_utterance_share_one_process",
                                "--test-threads=1",
                            ])
                            .env("ST_TEST_WHISPER_PORT", port.to_string())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                    })
                    .await
                    {
                        Ok(server) => return server.port,
                        Err(err) if err.contains("99") => {
                            last_err = err;
                            continue;
                        }
                        Err(err) => panic!("acquire failed: {err}"),
                    }
                }
                panic!("acquire failed after retries: {last_err}");
            };
            let recognition = async {
                let server = acquire(key.clone(), "CPU", |_| panic!("duplicate launch"))
                    .await
                    .unwrap();
                let options = crate::arguments::whisper(&st_core::ModelInferenceParams {
                    runtime_args: "-bs 2 --prompt 'New York'".into(),
                    ..Default::default()
                })
                .unwrap();
                let result = infer_wav(&server, vec![0; 64], "en", false, &options.fields)
                    .await
                    .unwrap();
                assert_eq!(result["text"], "hello");
                assert!(SERVER_USE.try_lock().is_err());
                server.port
            };
            let (a, b) = tokio::join!(biased; warmup, recognition);
            assert_eq!(a, b);
        }
    }
}

/// Stops any warm persistent `whisper-server` process to reclaim GPU VRAM & RAM immediately.
pub fn stop_whisper_server() {
    #[cfg(not(feature = "whisper-cpp"))]
    warm_server::stop();
}

/// Returns true if the requested Whisper model is already loaded in the warm `whisper-server` process.
pub fn is_whisper_model_warm(
    model_path: &Path,
    prefer_gpu: bool,
    params: &st_core::ModelInferenceParams,
) -> bool {
    #[cfg(not(feature = "whisper-cpp"))]
    {
        crate::arguments::whisper(params)
            .is_ok_and(|opts| warm_server::is_warm(model_path, prefer_gpu, &opts.startup))
    }
    #[cfg(feature = "whisper-cpp")]
    {
        let _ = (model_path, prefer_gpu, params);
        true
    }
}

/// Pre-loads the selected Whisper model onto GPU/CPU using `whisper-server` so the first live
/// utterance finishes in ~100–250ms instead of paying a multi-second cold-start penalty.
pub async fn warm_whisper_server(
    model_path: &Path,
    runtime_dir: &Path,
    runtime_mode: st_core::RuntimeResolutionMode,
    prefer_gpu: bool,
    params: &st_core::ModelInferenceParams,
) -> Result<String, AsrError> {
    #[cfg(not(feature = "whisper-cpp"))]
    {
        if let Some((srv_exe, dev_label)) =
            st_models::find_managed_whisper_server(runtime_dir, runtime_mode, prefer_gpu)
        {
            let session = warm_server::ensure_running(
                &srv_exe,
                model_path,
                &dev_label,
                prefer_gpu,
                &crate::arguments::whisper(params)?.startup,
            )
            .await
            .map_err(AsrError::Inference)?;
            return Ok(session.label);
        }
        Ok("whisper-cli".into())
    }
    #[cfg(feature = "whisper-cpp")]
    {
        let _ = (model_path, runtime_dir, runtime_mode, prefer_gpu, params);
        Ok("embedded".into())
    }
}

#[cfg(not(feature = "whisper-cpp"))]
fn encode_pcm_wav_in_memory(pcm_16khz: &[f32]) -> Result<Vec<u8>, AsrError> {
    let mut cursor = std::io::Cursor::new(Vec::with_capacity(pcm_16khz.len() * 2 + 64));
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec)
            .map_err(|e| AsrError::Inference(format!("WAV encode error: {e}")))?;
        for &s in pcm_16khz {
            let clamped = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer
                .write_sample(clamped)
                .map_err(|e| AsrError::Inference(format!("WAV sample error: {e}")))?;
        }
        writer
            .finalize()
            .map_err(|e| AsrError::Inference(format!("WAV finalize error: {e}")))?;
    }
    Ok(cursor.into_inner())
}

/// Native `whisper.cpp` GGML inference via `whisper-rs` (#43, #97).
#[cfg(feature = "whisper-cpp")]
pub async fn transcribe_whisper_cpp(
    model_path: &Path,
    pcm_16khz: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

    let model_path = model_path.to_path_buf();
    let pcm = pcm_16khz.to_vec();
    let req = req.clone();
    let options = crate::arguments::embedded(&req.params)?;

    tokio::task::spawn_blocking(move || {
        let mut ctx_params = WhisperContextParameters::default();
        ctx_params.use_gpu(!matches!(req.params.device, st_core::ComputeDevice::Cpu));
        if options.contains_key("--flash-attn") || options.contains_key("--no-flash-attn") {
            ctx_params.flash_attn(options.contains_key("--flash-attn"));
        }
        let ctx =
            WhisperContext::new_with_params(model_path.to_string_lossy().as_ref(), ctx_params)
                .map_err(|e| AsrError::Inference(format!("whisper.cpp load error: {e}")))?;

        let mut state = ctx
            .create_state()
            .map_err(|e| AsrError::Inference(format!("whisper.cpp state error: {e}")))?;

        let int = |name: &str| options.get(name).and_then(|v| v.parse::<i32>().ok());
        let float = |name: &str| options.get(name).and_then(|v| v.parse::<f32>().ok());
        let beam_size = int("--beam-size").unwrap_or(req.params.beam_size as i32);
        let strategy = if beam_size > 1 {
            SamplingStrategy::BeamSearch {
                beam_size,
                patience: 1.0,
            }
        } else {
            SamplingStrategy::Greedy {
                best_of: int("--best-of").unwrap_or(req.params.best_of.max(1) as i32),
            }
        };
        let mut params = FullParams::new(strategy);
        let threads = int("--threads").unwrap_or(req.params.cpu_threads as i32);
        if threads > 0 {
            params.set_n_threads(threads);
        }
        params.set_translate(req.translate_to_english);
        if req.source_language != "auto" && !req.source_language.is_empty() {
            params.set_language(Some(&req.source_language));
        }
        params.set_temperature(float("--temperature").unwrap_or(req.params.temperature));
        params.set_no_speech_thold(
            float("--no-speech-thold").unwrap_or(req.params.no_speech_threshold),
        );
        params.set_suppress_blank(req.params.suppress_blank);
        params.set_token_timestamps(
            req.params.word_timestamps || int("--max-len").is_some_and(|n| n > 0),
        );
        if let Some(prompt) = options
            .get("--prompt")
            .or(req.params.initial_prompt.as_ref())
            .filter(|p| !p.trim().is_empty())
        {
            if prompt.contains('\0') {
                return Err(AsrError::Inference(
                    "Invalid character in Whisper prompt.".into(),
                ));
            }
            params.set_initial_prompt(prompt);
        }
        if let Some(n) = int("--max-context").filter(|n| *n >= 0) {
            params.set_n_max_text_ctx(n);
        }
        if let Some(n) = int("--max-len") {
            params.set_max_len(n);
        }
        if let Some(n) = int("--audio-ctx") {
            params.set_audio_ctx(n);
        }
        if let Some(n) = float("--word-thold") {
            params.set_thold_pt(n);
        }
        if let Some(n) = float("--entropy-thold") {
            params.set_entropy_thold(n);
        }
        if let Some(n) = float("--logprob-thold") {
            params.set_logprob_thold(n);
        }
        if let Some(n) = float("--temperature-inc") {
            params.set_temperature_inc(n);
        }
        if options.contains_key("--no-fallback") {
            params.set_temperature_inc(0.);
        }
        if options.contains_key("--split-on-word") {
            params.set_split_on_word(true);
        }
        if options.contains_key("--suppress-nst") {
            params.set_suppress_nst(true);
        }

        state
            .full(params, &pcm)
            .map_err(|e| AsrError::Inference(format!("whisper.cpp decode error: {e}")))?;

        let n_segments = state.full_n_segments();
        let mut segments = Vec::with_capacity(n_segments as usize);
        for i in 0..n_segments {
            if let Some(seg) = state.get_segment(i) {
                let text = seg.to_str_lossy().unwrap_or_default().trim().to_string();
                if text.is_empty() {
                    continue;
                }
                let start_ms = req.time_offset_ms + (seg.start_timestamp().max(0) as u64 * 10);
                let end_ms = req.time_offset_ms + (seg.end_timestamp().max(0) as u64 * 10);
                segments.push(Segment::new(start_ms, end_ms, text));
            }
        }

        let accelerator = if matches!(req.params.device, st_core::ComputeDevice::Cpu) {
            RuntimeAccelerator::Cpu
        } else if cfg!(feature = "whisper-cuda") {
            RuntimeAccelerator::Cuda
        } else if cfg!(feature = "whisper-vulkan") {
            RuntimeAccelerator::Vulkan
        } else if cfg!(feature = "whisper-metal") {
            RuntimeAccelerator::Metal
        } else {
            RuntimeAccelerator::Cpu
        };

        Ok(AsrOutput {
            segments,
            detected_language: None,
            accelerator,
            inference_ms: 0,
            audio_duration_ms: 0,
        })
    })
    .await
    .map_err(|e| AsrError::Inference(e.to_string()))?
}

/// External managed `whisper.cpp` inference:
/// 1) Prefers persistent warm `whisper-server` (in-memory WAV over localhost HTTP — ~10-20x faster live!)
/// 2) Falls back transparently to one-shot `whisper-cli` if `whisper-server` is missing or fails.
#[cfg(not(feature = "whisper-cpp"))]
pub async fn transcribe_whisper_cpp(
    model_path: &Path,
    pcm_16khz: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    use st_models::{find_managed_whisper_cli, find_managed_whisper_server};
    use std::process::Stdio;

    let options = crate::arguments::whisper(&req.params)?;
    let prefer_gpu = !matches!(req.params.device, st_core::ComputeDevice::Cpu);
    let rt_dir = req
        .runtime_dir
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("runtimes"));

    // Fast path: keep model hot in GPU VRAM via persistent whisper-server
    if let Some((srv_exe, dev_label)) =
        find_managed_whisper_server(&rt_dir, req.runtime_mode, prefer_gpu)
    {
        if let Ok(session) = warm_server::ensure_running(
            &srv_exe,
            model_path,
            &dev_label,
            prefer_gpu,
            &options.startup,
        )
        .await
        {
            let wav_bytes = encode_pcm_wav_in_memory(pcm_16khz)?;
            let lang = if req.source_language.trim().is_empty() {
                "auto"
            } else {
                req.source_language.trim()
            };
            match warm_server::infer_wav(
                &session,
                wav_bytes,
                lang,
                req.translate_to_english,
                &options.fields,
            )
            .await
            {
                Ok(parsed) => {
                    let detected_language = parsed
                        .get("language")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let mut segments = Vec::new();
                    if let Some(items) = parsed.get("segments").and_then(|v| v.as_array()) {
                        for item in items {
                            let text = item
                                .get("text")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            if text.is_empty() {
                                continue;
                            }
                            let start_s = item.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
                            let end_s = item.get("end").and_then(|v| v.as_f64()).unwrap_or(start_s);
                            let from_ms = (start_s.max(0.0) * 1000.0).round() as u64;
                            let to_ms = (end_s.max(start_s) * 1000.0).round() as u64;
                            segments.push(Segment::new(
                                req.time_offset_ms + from_ms,
                                req.time_offset_ms + to_ms,
                                text,
                            ));
                        }
                    } else if let Some(txt) = parsed.get("text").and_then(|v| v.as_str()) {
                        let t = txt.trim();
                        if !t.is_empty() {
                            let dur_ms = (pcm_16khz.len() as u64 * 1000) / 16_000;
                            segments.push(Segment::new(
                                req.time_offset_ms,
                                req.time_offset_ms + dur_ms,
                                t,
                            ));
                        }
                    }
                    let accelerator = match if prefer_gpu {
                        session.label.as_str()
                    } else {
                        "CPU"
                    } {
                        "CUDA" => RuntimeAccelerator::Cuda,
                        "Vulkan" => RuntimeAccelerator::Vulkan,
                        "Metal" => RuntimeAccelerator::Metal,
                        _ => RuntimeAccelerator::Cpu,
                    };
                    return Ok(AsrOutput {
                        segments,
                        detected_language,
                        accelerator,
                        inference_ms: 0,
                        audio_duration_ms: 0,
                    });
                }
                Err(e) => {
                    tracing::warn!(
                        "whisper-server failed ({e}); stopping and falling back to whisper-cli"
                    );
                    warm_server::stop();
                }
            }
        }
    }

    // Fallback path: one-shot whisper-cli subprocess
    let Some((cli_path, dev_label)) =
        find_managed_whisper_cli(&rt_dir, req.runtime_mode, prefer_gpu)
    else {
        return Err(AsrError::Inference(
            "Managed whisper.cpp runtime is not installed. Open Settings -> Performance (or STT / ASR) to install a whisper.cpp runtime pack, or switch Runtime Resolution Mode to Auto/System.".into(),
        ));
    };

    let tmp_dir = std::env::temp_dir().join("speech-translate-whisper");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let stem = format!(
        "st-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let wav_path = tmp_dir.join(format!("{stem}.wav"));
    let out_prefix = tmp_dir.join(&stem);
    let json_path = tmp_dir.join(format!("{stem}.json"));

    let wav_bytes = encode_pcm_wav_in_memory(pcm_16khz)?;
    tokio::fs::write(&wav_path, wav_bytes)
        .await
        .map_err(|e| AsrError::Inference(format!("WAV write error: {e}")))?;

    let mut cmd = tokio::process::Command::new(&cli_path);
    cmd.arg("-m")
        .arg(model_path)
        .arg("-f")
        .arg(&wav_path)
        .arg("-oj")
        .arg("-of")
        .arg(&out_prefix)
        .arg("--no-prints")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if req.source_language != "auto" && !req.source_language.trim().is_empty() {
        cmd.arg("-l").arg(req.source_language.trim());
    } else {
        cmd.arg("-l").arg("auto");
    }
    if req.translate_to_english {
        cmd.arg("-tr");
    }
    if !prefer_gpu {
        cmd.arg("-ng");
    }
    cmd.args(&options.cli);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().await.map_err(|e| {
        let _ = std::fs::remove_file(&wav_path);
        let _ = std::fs::remove_file(&json_path);
        AsrError::Inference(format!(
            "Failed to launch whisper-cli at '{}': {e}",
            cli_path.display()
        ))
    })?;

    let _ = std::fs::remove_file(&wav_path);
    if !output.status.success() {
        let _ = std::fs::remove_file(&json_path);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AsrError::Inference(format!(
            "whisper-cli exited with {}: {}",
            output.status,
            stderr.trim()
        )));
    }

    let raw_json = std::fs::read_to_string(&json_path).map_err(|e| {
        AsrError::Inference(format!("whisper-cli did not produce JSON transcript: {e}"))
    })?;
    let _ = std::fs::remove_file(&json_path);

    let parsed: serde_json::Value = serde_json::from_str(&raw_json)
        .map_err(|e| AsrError::Inference(format!("Invalid whisper-cli JSON output: {e}")))?;

    let detected_language = parsed
        .get("result")
        .and_then(|r| r.get("language"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut segments = Vec::new();
    if let Some(items) = parsed.get("transcription").and_then(|v| v.as_array()) {
        for item in items {
            let text = item
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                continue;
            }
            let from_ms = item
                .get("offsets")
                .and_then(|o| o.get("from"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let to_ms = item
                .get("offsets")
                .and_then(|o| o.get("to"))
                .and_then(|v| v.as_u64())
                .unwrap_or(from_ms);
            segments.push(Segment::new(
                req.time_offset_ms + from_ms,
                req.time_offset_ms + to_ms,
                text,
            ));
        }
    }

    let accelerator = match if prefer_gpu {
        dev_label.as_str()
    } else {
        "CPU"
    } {
        "CUDA" => RuntimeAccelerator::Cuda,
        "Vulkan" => RuntimeAccelerator::Vulkan,
        "Metal" => RuntimeAccelerator::Metal,
        _ => RuntimeAccelerator::Cpu,
    };

    Ok(AsrOutput {
        segments,
        detected_language,
        accelerator,
        inference_ms: 0,
        audio_duration_ms: 0,
    })
}

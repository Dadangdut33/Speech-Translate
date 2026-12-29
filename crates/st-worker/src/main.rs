mod sherpa;
use clap::Parser;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};

/// Lightweight isolated worker process (`st-worker`) managed by `WorkerManager`.
/// Isolates local model inference (ASR, NMT, TTS) into dedicated OS processes so
/// unloading or idle auto-unload reclaims 100% of GPU VRAM and host RAM immediately.
#[derive(Parser, Debug)]
#[command(name = "st-worker", version)]
struct Args {
    /// Worker role: asr | translation | tts
    #[arg(long, default_value = "asr")]
    role: String,
    /// Optional runtime pack directory (e.g. `{base_dir}/runtimes/onnx`)
    #[arg(long, default_value = "")]
    runtime_dir: String,
    /// Loaded model identifier
    #[arg(long, default_value = "")]
    model: String,
    /// Use the framed offline recognition protocol instead of the generic worker.
    #[arg(long)]
    sherpa_api: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum WorkerRequest {
    Ping,
    Status,
    WarmModel { model_id: String },
    Shutdown,
}

#[derive(Debug, Serialize)]
struct WorkerReply {
    ok: bool,
    role: String,
    model: String,
    message: String,
}

fn main() {
    let args = Args::parse();
    if let Some(api) = args.sherpa_api {
        if let Err(reason) = sherpa::serve(&api, &args.runtime_dir) {
            eprintln!("ST-ERROR {reason}");
            std::process::exit(1);
        }
        return;
    }
    let mut active_model = args.model;
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    let ready = WorkerReply {
        ok: true,
        role: args.role.clone(),
        model: active_model.clone(),
        message: format!("worker ready (runtime_dir={})", args.runtime_dir),
    };
    if let Ok(line) = serde_json::to_string(&ready) {
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    }

    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<WorkerRequest>(trimmed) {
            Ok(WorkerRequest::Ping) => WorkerReply {
                ok: true,
                role: args.role.clone(),
                model: active_model.clone(),
                message: "pong".into(),
            },
            Ok(WorkerRequest::Status) => WorkerReply {
                ok: true,
                role: args.role.clone(),
                model: active_model.clone(),
                message: "running".into(),
            },
            Ok(WorkerRequest::WarmModel { model_id }) => {
                active_model = model_id;
                WorkerReply {
                    ok: true,
                    role: args.role.clone(),
                    model: active_model.clone(),
                    message: "warmed".into(),
                }
            }
            Ok(WorkerRequest::Shutdown) => {
                let bye = WorkerReply {
                    ok: true,
                    role: args.role.clone(),
                    model: active_model.clone(),
                    message: "shutting_down".into(),
                };
                if let Ok(j) = serde_json::to_string(&bye) {
                    let _ = writeln!(stdout, "{j}");
                    let _ = stdout.flush();
                }
                break;
            }
            Err(e) => WorkerReply {
                ok: false,
                role: args.role.clone(),
                model: active_model.clone(),
                message: format!("invalid request: {e}"),
            },
        };
        if let Ok(j) = serde_json::to_string(&reply) {
            let _ = writeln!(stdout, "{j}");
            let _ = stdout.flush();
        }
    }
}

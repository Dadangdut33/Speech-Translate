use interprocess::local_socket::{
    GenericNamespaced, ListenerOptions, Name, ToNsName, tokio::prelude::*,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("Invalid IPC socket name '{0}': {1}")]
    InvalidName(String, String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// JSON-RPC style IPC commands supported by `stctl` and external automation tools.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcCommand {
    Ping,
    Status,
    RecordStart,
    RecordStop,
    RecordToggle,
    SubtitleClear,
    OverlayToggle,
    ProfileList,
    ProfileUse { profile_id: String },
    OpenFiles { paths: Vec<String> },
    ShowMainWindow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl IpcResponse {
    pub fn ok(message: impl Into<String>, data: Option<serde_json::Value>) -> Self {
        Self {
            ok: true,
            message: message.into(),
            data,
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: message.into(),
            data: None,
        }
    }
}

pub struct IncomingIpcCall {
    pub command: IpcCommand,
    pub reply_tx: tokio::sync::oneshot::Sender<IpcResponse>,
}

#[derive(Debug, Clone)]
pub struct IpcDebugEvent {
    pub source: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct IpcDebugSnapshot {
    pub ipc_listening: bool,
    pub ipc_socket_name: String,
    pub ipc_requests_total: u64,
    pub ipc_last_error: Option<String>,
    pub obs_listening: bool,
    pub obs_port: u16,
    pub obs_active_clients: usize,
    pub obs_total_connections: u64,
    pub obs_broadcasts_total: u64,
    pub obs_last_payload: String,
    pub obs_last_error: Option<String>,
    pub recent_events: VecDeque<IpcDebugEvent>,
}

impl IpcDebugSnapshot {
    pub fn push_event(&mut self, source: &str, level: &str, message: impl Into<String>) {
        self.recent_events.push_back(IpcDebugEvent {
            source: source.to_string(),
            level: level.to_string(),
            message: message.into(),
        });
        while self.recent_events.len() > 250 {
            self.recent_events.pop_front();
        }
    }
}

pub type SharedIpcDebug = Arc<Mutex<IpcDebugSnapshot>>;

pub fn new_ipc_debug() -> SharedIpcDebug {
    Arc::new(Mutex::new(IpcDebugSnapshot::default()))
}

fn make_socket_name(socket_name: &str) -> Result<Name<'static>, IpcError> {
    let owned = format!("{socket_name}.sock");
    owned
        .to_ns_name::<GenericNamespaced>()
        .map_err(|e| IpcError::InvalidName(socket_name.into(), e.to_string()))
}

/// Starts the cross-platform local IPC server (Named Pipe on Windows, Unix Socket on Linux/macOS).
pub async fn start_ipc_server(
    socket_name: &str,
    cancel: CancellationToken,
) -> Result<mpsc::UnboundedReceiver<IncomingIpcCall>, IpcError> {
    start_ipc_server_with_debug(socket_name, cancel, None).await
}

/// Starts the local IPC server while recording live diagnostics into `debug`.
pub async fn start_ipc_server_with_debug(
    socket_name: &str,
    cancel: CancellationToken,
    debug: Option<SharedIpcDebug>,
) -> Result<mpsc::UnboundedReceiver<IncomingIpcCall>, IpcError> {
    let name = match make_socket_name(socket_name) {
        Ok(n) => n,
        Err(e) => {
            if let Some(d) = &debug {
                if let Ok(mut g) = d.lock() {
                    g.ipc_listening = false;
                    g.ipc_last_error = Some(e.to_string());
                    g.push_event("IPC", "ERROR", e.to_string());
                }
            }
            return Err(e);
        }
    };
    let listener = match ListenerOptions::new().name(name).create_tokio() {
        Ok(l) => l,
        Err(e) => {
            if let Some(d) = &debug {
                if let Ok(mut g) = d.lock() {
                    g.ipc_listening = false;
                    g.ipc_last_error = Some(e.to_string());
                    g.push_event(
                        "IPC",
                        "ERROR",
                        format!("Failed to bind '{socket_name}': {e}"),
                    );
                }
            }
            return Err(IpcError::Io(e));
        }
    };

    if let Some(d) = &debug {
        if let Ok(mut g) = d.lock() {
            g.ipc_listening = true;
            g.ipc_socket_name = socket_name.to_string();
            g.ipc_last_error = None;
            g.push_event(
                "IPC",
                "INFO",
                format!("Listening on socket '{socket_name}'"),
            );
        }
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let dbg_loop = debug.clone();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    if let Some(d) = &dbg_loop {
                        if let Ok(mut g) = d.lock() {
                            g.ipc_listening = false;
                            g.push_event("IPC", "INFO", "IPC server stopped");
                        }
                    }
                    break;
                }
                accepted = listener.accept() => {
                    let Ok(stream) = accepted else { continue };
                    let tx = tx.clone();
                    let dbg_req = dbg_loop.clone();
                    tokio::spawn(async move {
                        let stream = Arc::new(stream);
                        let mut lines = BufReader::new(&*stream).lines();
                        if let Ok(Some(line)) = lines.next_line().await {
                            let response = match serde_json::from_str::<IpcCommand>(&line) {
                                Ok(command) => {
                                    if let Some(d) = &dbg_req {
                                        if let Ok(mut g) = d.lock() {
                                            g.ipc_requests_total += 1;
                                            g.push_event("IPC", "REQ", format!("{command:?}"));
                                        }
                                    }
                                    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                                    if tx.send(IncomingIpcCall { command, reply_tx }).is_ok() {
                                        reply_rx.await.unwrap_or_else(|_| IpcResponse::err("Handler dropped"))
                                    } else {
                                        IpcResponse::err("IPC dispatcher closed")
                                    }
                                }
                                Err(e) => {
                                    if let Some(d) = &dbg_req {
                                        if let Ok(mut g) = d.lock() {
                                            g.push_event("IPC", "ERROR", format!("Invalid JSON: {e}"));
                                        }
                                    }
                                    IpcResponse::err(format!("Invalid command JSON: {e}"))
                                }
                            };
                            if let Ok(mut out) = serde_json::to_string(&response) {
                                out.push('\n');
                                let mut writer = &*stream;
                                let _ = writer.write_all(out.as_bytes()).await;
                                let _ = writer.flush().await;
                            }
                        }
                    });
                }
            }
        }
    });

    Ok(rx)
}

/// Sends a single IPC command from `stctl` CLI (or a secondary instance) to the running app.
pub async fn send_ipc_command(
    socket_name: &str,
    cmd: &IpcCommand,
) -> Result<IpcResponse, IpcError> {
    let name = make_socket_name(socket_name)?;
    let stream = LocalSocketStream::connect(name).await?;
    let mut payload = serde_json::to_string(cmd)?;
    payload.push('\n');
    let mut writer = &stream;
    writer.write_all(payload.as_bytes()).await?;
    writer.flush().await?;

    let mut line = String::new();
    let mut buf = BufReader::new(&stream);
    buf.read_line(&mut line).await?;
    let resp = serde_json::from_str::<IpcResponse>(line.trim())?;
    Ok(resp)
}

/// Optional local HTTP/SSE live caption bridge for OBS Browser Source & Stream Deck.
pub async fn start_obs_caption_bridge(
    port: u16,
    subtitle_rx: broadcast::Receiver<String>,
    cancel: CancellationToken,
) -> std::io::Result<()> {
    start_obs_caption_bridge_with_debug(port, subtitle_rx, cancel, None).await
}

/// Starts the OBS Browser Source HTTP/SSE caption bridge while exposing live client counts and logs.
pub async fn start_obs_caption_bridge_with_debug(
    port: u16,
    mut subtitle_rx: broadcast::Receiver<String>,
    cancel: CancellationToken,
    debug: Option<SharedIpcDebug>,
) -> std::io::Result<()> {
    let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => l,
        Err(e) => {
            if let Some(d) = &debug {
                if let Ok(mut g) = d.lock() {
                    g.obs_listening = false;
                    g.obs_port = port;
                    g.obs_last_error = Some(e.to_string());
                    g.push_event(
                        "OBS",
                        "ERROR",
                        format!("Failed to bind 127.0.0.1:{port}: {e}"),
                    );
                }
            }
            return Err(e);
        }
    };

    if let Some(d) = &debug {
        if let Ok(mut g) = d.lock() {
            g.obs_listening = true;
            g.obs_port = port;
            g.obs_last_error = None;
            g.push_event(
                "OBS",
                "INFO",
                format!("OBS Bridge listening on http://127.0.0.1:{port}/"),
            );
        }
    }

    let (live_tx, _) = broadcast::channel::<String>(64);
    let forward_tx = live_tx.clone();
    let dbg_fwd = debug.clone();
    tokio::spawn(async move {
        while let Ok(msg) = subtitle_rx.recv().await {
            if let Some(d) = &dbg_fwd {
                if let Ok(mut g) = d.lock() {
                    g.obs_broadcasts_total += 1;
                    g.obs_last_payload = msg.clone();
                    if !msg.trim().is_empty() {
                        let preview: String = msg.chars().take(80).collect();
                        g.push_event("OBS", "TX", format!("Broadcast: {preview}"));
                    }
                }
            }
            let _ = forward_tx.send(msg);
        }
    });

    let dbg_loop = debug.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    if let Some(d) = &dbg_loop {
                        if let Ok(mut g) = d.lock() {
                            g.obs_listening = false;
                            g.obs_active_clients = 0;
                            g.push_event("OBS", "INFO", "OBS Bridge stopped");
                        }
                    }
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((mut sock, peer)) = accepted else { continue };
                    let mut rx = live_tx.subscribe();
                    let dbg_conn = dbg_loop.clone();
                    tokio::spawn(async move {
                        let mut buf = [0u8; 1024];
                        let Ok(n) = tokio::io::AsyncReadExt::read(&mut sock, &mut buf).await else { return };
                        let req = String::from_utf8_lossy(&buf[..n]);
                        if req.starts_with("GET /events") {
                            if let Some(d) = &dbg_conn {
                                if let Ok(mut g) = d.lock() {
                                    g.obs_active_clients += 1;
                                    g.obs_total_connections += 1;
                                    g.push_event("OBS", "CONN", format!("SSE client connected ({peer})"));
                                }
                            }
                            let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\n\r\n";
                            let _ = sock.write_all(header.as_bytes()).await;
                            while let Ok(line) = rx.recv().await {
                                let event = format!("data: {}\n\n", line.replace('\n', " "));
                                if sock.write_all(event.as_bytes()).await.is_err() {
                                    break;
                                }
                            }
                            if let Some(d) = &dbg_conn {
                                if let Ok(mut g) = d.lock() {
                                    g.obs_active_clients = g.obs_active_clients.saturating_sub(1);
                                    g.push_event("OBS", "CONN", format!("SSE client disconnected ({peer})"));
                                }
                            }
                        } else {
                            if let Some(d) = &dbg_conn {
                                if let Ok(mut g) = d.lock() {
                                    g.obs_total_connections += 1;
                                    let first_line = req.lines().next().unwrap_or("GET /");
                                    g.push_event("OBS", "HTTP", format!("{peer} -> {first_line}"));
                                }
                            }
                            let html = r#"<!doctype html><html><head><meta charset="utf-8"><style>
body{margin:0;background:transparent;font-family:"Segoe UI",sans-serif;color:#fff;text-shadow:0 2px 6px rgba(0,0,0,.9);display:flex;align-items:flex-end;justify-content:center;height:100vh;}
#cap{padding:14px 24px;margin-bottom:24px;font-size:32px;font-weight:600;text-align:center;max-width:92%;}
</style></head><body><div id="cap"></div><script>
const es=new EventSource('/events');
es.onmessage=(e)=>{document.getElementById('cap').textContent=e.data;};
</script></body></html>"#;
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{html}",
                                html.len()
                            );
                            let _ = sock.write_all(resp.as_bytes()).await;
                        }
                    });
                }
            }
        }
    });

    Ok(())
}

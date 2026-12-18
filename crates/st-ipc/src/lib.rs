use interprocess::local_socket::{
    GenericNamespaced, ListenerOptions, Name, ToNsName,
    tokio::prelude::*,
};
use serde::{Deserialize, Serialize};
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
    let name = make_socket_name(socket_name)?;
    let listener = ListenerOptions::new().name(name).create_tokio()?;
    let (tx, rx) = mpsc::unbounded_channel();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok(stream) = accepted else { continue };
                    let tx = tx.clone();
                    tokio::spawn(async move {
                        let stream = std::sync::Arc::new(stream);
                        let mut lines = BufReader::new(&*stream).lines();
                        if let Ok(Some(line)) = lines.next_line().await {
                            let response = match serde_json::from_str::<IpcCommand>(&line) {
                                Ok(command) => {
                                    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                                    if tx.send(IncomingIpcCall { command, reply_tx }).is_ok() {
                                        reply_rx.await.unwrap_or_else(|_| IpcResponse::err("Handler dropped"))
                                    } else {
                                        IpcResponse::err("IPC dispatcher closed")
                                    }
                                }
                                Err(e) => IpcResponse::err(format!("Invalid command JSON: {e}")),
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
pub async fn send_ipc_command(socket_name: &str, cmd: &IpcCommand) -> Result<IpcResponse, IpcError> {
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
    mut subtitle_rx: broadcast::Receiver<String>,
    cancel: CancellationToken,
) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let (live_tx, _) = broadcast::channel::<String>(64);
    let forward_tx = live_tx.clone();
    tokio::spawn(async move {
        while let Ok(msg) = subtitle_rx.recv().await {
            let _ = forward_tx.send(msg);
        }
    });

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((mut sock, _)) = accepted else { continue };
                    let mut rx = live_tx.subscribe();
                    tokio::spawn(async move {
                        let mut buf = [0u8; 1024];
                        let Ok(n) = tokio::io::AsyncReadExt::read(&mut sock, &mut buf).await else { return };
                        let req = String::from_utf8_lossy(&buf[..n]);
                        if req.starts_with("GET /events") {
                            let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\n\r\n";
                            let _ = sock.write_all(header.as_bytes()).await;
                            while let Ok(line) = rx.recv().await {
                                let event = format!("data: {}\n\n", line.replace('\n', " "));
                                if sock.write_all(event.as_bytes()).await.is_err() {
                                    break;
                                }
                            }
                        } else {
                            let html = r#"<!doctype html><html><head><meta charset="utf-8"><style>
body{margin:0;background:transparent;font-family:"Segoe UI",sans-serif;color:#fff;text-shadow:0 2px 6px rgba(0,0,0,.9);}
#cap{padding:16px 24px;font-size:32px;font-weight:600;text-align:center;}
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

//! Exercise a local CPU build on CI. No releases or artifacts.
use st_models::runtimes::{RuntimeInstallEvent, RuntimePackId};
#[tokio::main]
async fn main() -> Result<(), String> {
    let name = std::env::args().nth(1).ok_or("Missing runtime name")?;
    let Some(RuntimePackId::Speech(engine)) = RuntimePackId::from_str_id(&name) else {
        return Err("Unknown speech runtime".into());
    };
    let root = std::env::temp_dir().join(format!("st-pack-{}", uuid::Uuid::new_v4()));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            if let RuntimeInstallEvent::Log(msg) = ev {
                eprintln!("{msg}");
            }
        }
    });
    let marker = st_models::speech_build::build_and_install(
        RuntimePackId::Speech(engine),
        st_models::speech_build::BuildDevice::Cpu,
        &root,
        Default::default(),
        tx,
    )
    .await?;
    let file = marker.primary_file;
    let folder = st_models::pack_dir(&root, RuntimePackId::Speech(engine));
    let path = folder.join(&file);
    if !path.is_file() {
        return Err("Missing runtime executable".into());
    }
    std::fs::remove_dir_all(root).map_err(|e| e.to_string())
}

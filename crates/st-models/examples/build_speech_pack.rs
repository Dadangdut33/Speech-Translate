//! Builds a single optional CPU runtime for the release workflow.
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
    let marker =
        st_models::speech_build::build_and_install(engine, &root, Default::default(), tx).await?;
    let file = marker.primary_file;
    let folder = st_models::pack_dir(&root, RuntimePackId::Speech(engine));
    let path = folder.join(&file);
    std::fs::create_dir_all("dist").map_err(|e| e.to_string())?;
    let archive = format!(
        "dist/runtime-{name}-{}-{}.zip",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let write = |e: std::io::Error| e.to_string();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).map_err(write)?);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file(file, opts.unix_permissions(0o755))
        .map_err(|e| e.to_string())?;
    std::io::copy(&mut std::fs::File::open(path).map_err(write)?, &mut zip).map_err(write)?;
    zip.start_file("LICENSE", opts).map_err(|e| e.to_string())?;
    std::io::copy(
        &mut std::fs::File::open("LICENSE").map_err(write)?,
        &mut zip,
    )
    .map_err(write)?;
    for license in ["LICENSE-MIT", "LICENSE-APACHE"] {
        let source = folder.join(license);
        if source.is_file() {
            zip.start_file(license, opts).map_err(|e| e.to_string())?;
            std::io::copy(&mut std::fs::File::open(source).map_err(write)?, &mut zip)
                .map_err(write)?;
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    std::fs::remove_dir_all(&root).map_err(write)?;
    println!("{archive}");
    Ok(())
}

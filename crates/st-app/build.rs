fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    if let Err(err) =
        embed_resource::compile_for("app.rc", &["speech-translate"], embed_resource::NONE)
            .manifest_required()
    {
        panic!("Failed to embed the Windows application icon: {err:?}");
    }
}

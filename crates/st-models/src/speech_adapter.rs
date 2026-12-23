//! Add offline-only entrypoints to pinned upstream Cargo checkouts.
//! Never write to the user's source tree or to Cargo's registry cache.
use std::{fs, io, path::Path};

const LOCAL: &str = r#"
    let local = std::path::PathBuf::from(std::env::var_os("ST_MODEL_DIR").ok_or_else(|| anyhow::anyhow!("Missing model folder"))?);
"#;
fn replace(source: &mut String, start: &str, end: &str, content: &str) -> io::Result<()> {
    let mismatch = || io::Error::other("The upstream speech loader has changed");
    let i = source.find(start).ok_or_else(mismatch)?;
    let j = source[i..].find(end).ok_or_else(mismatch)?;
    source.replace_range(i..i + j, content);
    Ok(())
}

fn localize(mut source: String, kyutai: bool) -> io::Result<String> {
    if kyutai {
        replace(
            &mut source,
            "let api = hf_hub::api::sync::Api::new()?",
            "let config_file =",
            LOCAL,
        )?;
        for name in [
            r#""config.json""#,
            "&args.model_path",
            "&config.mimi_name",
            "&config.tokenizer_name",
        ] {
            source = source.replace(
                &format!("repo.get({name})?"),
                &format!("local.join({name})"),
            );
        }
        source = source.replace(
            "model.run(pcm)?;",
            r#"println!("ST_AUDIO_PREFIX {}", model.config.stt_config.audio_silence_prefix_seconds);
    model.run(pcm)?;"#,
        );
    } else {
        source = source.replace("use candle_examples::hub::Api;", "");
        replace(
            &mut source,
            "let (default_model, default_revision)",
            "let config: Config =",
            &format!(
                "{LOCAL}{}",
                r#"
    println!("Using device: {:?}", device);
    let input = std::path::PathBuf::from(args.input.ok_or_else(|| anyhow::anyhow!("Missing WAV"))?);
    let config_filename = local.join("config.json");
    let tokenizer_filename = local.join("tokenizer.json");
    let weights_filename = local.join("model.safetensors");
    "#
            ),
        )?;
    }
    let marker = r#"println!("Using device: {:?}", device);"#;
    if !source.contains(marker) || source.contains("repo.get(") || source.contains("Api::new()") {
        return Err(io::Error::other("Unexpected upstream speech loader"));
    }
    Ok(source.replace(marker, &format!("{marker}{}",r#"
    anyhow::ensure!(std::env::var_os("ST_REQUIRE_GPU").is_none() || device.is_cuda() || device.is_metal(), "GPU unavailable");
    "#)))
}

pub fn prepare(checkout: &Path, mode: &str) -> io::Result<()> {
    let (manifest, target, directory, name) = match mode {
        "whisper" => (
            "candle-examples",
            "example",
            "examples/whisper",
            "st-candle-whisper",
        ),
        "voxtral" => (
            "candle-examples",
            "example",
            "examples/voxtral",
            "st-candle-voxtral",
        ),
        "kyutai" => ("stt-rs", "bin", "src", "st-kyutai"),
        _ => return Err(io::Error::other("Unknown local speech runtime")),
    };
    let root = checkout.join(manifest);
    let src = root.join(directory);
    let output = src.join(format!("{name}.rs"));
    let code = if mode == "voxtral" {
        include_str!("../../../runtimes/candle-voxtral/main.rs").to_owned()
    } else {
        localize(fs::read_to_string(src.join("main.rs"))?, mode == "kyutai")?
    };
    if output.exists() && fs::read_to_string(&output)? != code {
        return Err(io::Error::other("Use a fresh upstream checkout"));
    }
    fs::write(output, code)?;
    let path = root.join("Cargo.toml");
    let mut manifest = fs::read_to_string(&path)?;
    let target_path = format!("path = \"{directory}/{name}.rs\"");
    if !manifest.contains(&target_path) {
        manifest.push_str(&format!(
            "\n[[{target}]]\nname = \"{name}\"\n{target_path}\n"
        ));
        if mode == "kyutai" && !manifest.contains("[workspace]") {
            manifest.push_str("\n[workspace]\n");
        }
        fs::write(path, manifest)?;
    }
    Ok(())
}

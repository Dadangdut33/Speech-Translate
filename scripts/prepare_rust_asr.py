"""Generate an offline Cargo target in a local checkout of a supported upstream example."""

import argparse
from pathlib import Path


def localize(source, engine):
    """Keep the recognizer upstream and replace its Hugging Face loader with local paths."""
    loader = 'let local = std::path::PathBuf::from(std::env::var_os("ST_MODEL_DIR").ok_or_else(|| anyhow::anyhow!("ST_MODEL_DIR is missing"))?);'
    if engine == "whisper":
        source = source.replace("use candle_examples::hub::Api;", "")
        start = source.index("let (default_model, default_revision)")
        end = source.index("let config: Config =", start)
        source = source[:start] + loader + """
    println!("Using device: {:?}", device);
    let input = std::path::PathBuf::from(args.input.ok_or_else(|| anyhow::anyhow!("Missing WAV"))?);
    let config_filename = local.join("config.json");
    let tokenizer_filename = local.join("tokenizer.json");
    let weights_filename = local.join("model.safetensors");
    """ + source[end:]
    else:
        start = source.index("let api = hf_hub::api::sync::Api::new()?")
        end = source.index("let config_file =", start)
        source = source[:start] + loader + " " + source[end:]
        for name in ['"config.json"', "&args.model_path", "&config.mimi_name", "&config.tokenizer_name"]:
            source = source.replace(f"repo.get({name})?", f"local.join({name})")
    marker = 'println!("Using device: {:?}", device);'
    if marker not in source:
        raise ValueError("Unrecognized device initialization")
    source = source.replace(marker, marker + """
    anyhow::ensure!(std::env::var_os("ST_REQUIRE_GPU").is_none() || device.is_cuda() || device.is_metal(), "GPU unavailable");
    """)
    if "repo.get(" in source or "Api::new()" in source:
        raise ValueError("Unrecognized upstream loader")
    return source


def prepare(engine, checkout):
    if engine == "whisper":
        source = checkout / "candle-examples/examples/whisper/main.rs"
        output = source.with_name("st-candle-whisper.rs")
        # Keep relative includes and module paths rooted in the original example folder.
        manifest = checkout / "candle-examples/Cargo.toml"
        target = '[[example]]\nname = "st-candle-whisper"\npath = "examples/whisper/st-candle-whisper.rs"\n'
    else:
        source = checkout / "stt-rs/src/main.rs"
        output = source.with_name("st-kyutai.rs")
        manifest = checkout / "stt-rs/Cargo.toml"
        target = '[[bin]]\nname = "st-kyutai"\npath = "src/st-kyutai.rs"\n'
    if engine == "kyutai" and "[workspace]" not in manifest.read_text(encoding="utf-8"):
        # Permit a local checkout under this repository's target directory.
        target += "\n[workspace]\n"
    code = localize(source.read_text(encoding="utf-8"), engine)
    if output.exists() and output.read_text(encoding="utf-8") != code:
        raise FileExistsError(output)
    output.write_text(code, encoding="utf-8")
    if target.splitlines()[2] not in manifest.read_text(encoding="utf-8"):
        with manifest.open("a", encoding="utf-8") as handle:
            handle.write("\n" + target)
    print(f"Prepared {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", choices=["whisper", "kyutai"])
    parser.add_argument("checkout", type=Path)
    args = parser.parse_args()
    prepare(args.engine, args.checkout)

# Local speech runtimes

1. In **Settings → STT / ASR**, select the speech engine. Choose **Auto** or **App only** for managed runtimes.
2. **Install** downloads a compatible upstream release. **Latest** is the default. Use the version selector to pin a different release for this session. **Build** compiles from pinned source when a supported upstream binary is unavailable. Qwen3-ASR, Candle Whisper, Candle Voxtral and Kyutai use local builds.
3. **Import** accepts a trusted HTTPS archive link (ZIP, TGZ or TAR.GZ). You can also browse for a local runtime. Imported executables run with your account permissions. Verify the publisher before importing.
4. Select **Get** to download weights and **Use** to select a model. **Add custom model** associates files with a compatible architecture on the current engine tab. For multi-file checkpoints, select the folder containing the weights, configuration and tokenizer.

The app loads cached catalog data offline. Opening an engine checks for updates after 24 hours. **Refresh** requests a fresh listing. The app checks file sizes on Hugging Face, discovers new whisper.cpp checkpoints and reads the [Trit catalog](https://hi9841.github.io/trit/models/). Your custom models and edits take precedence.

**Model recommendations** has separate CPU and GPU views. Compare [Trit CPU measurements](https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#select-a-model), [whisper.cpp RAM estimates](https://github.com/ggml-org/whisper.cpp#memory-usage) and [OpenAI's reference VRAM figures](https://github.com/openai/whisper#available-models-and-languages). Quantization, backend, audio length and other applications affect actual memory use. A dash means no documented estimate is available.

### Local build requirements

Install Rust with Cargo and a native C++ toolchain. Allow several GB of free space and internet access. Candle and Kyutai also need Git. Kyutai and whisper.cpp need CMake. On Windows, launch from an x64 Visual Studio developer shell. On Linux, install the distribution's development tools. On macOS, install Xcode and the command line tools.

For Qwen3-ASR, Candle Whisper and Kyutai, choose CPU, CUDA on NVIDIA Windows/Linux x64 systems with the CUDA toolkit, or Metal on Apple Silicon with the Metal compiler. Candle Voxtral supports CPU and CUDA. Select the corresponding profile device. The whisper.cpp Vulkan build also needs the Vulkan SDK. The release workflow checks CPU builds on Windows x64, Linux x64 and Apple Silicon. It does not publish runtime binaries.

| Runtime | Executable | Models in Speech Translate | Device selection |
| --- | --- | --- | --- |
| [Qwen ASR](https://github.com/huanglizhuo/QwenASR) | `qwen-asr` | Qwen3-ASR 0.6B and 1.7B | CPU |
| [Qwen3-ASR](https://github.com/alan890104/qwen3-asr-rs) | `st-qwen3-asr` | Qwen3-ASR 0.6B and 1.7B | CPU or a CUDA / Metal build |
| [Trit](https://github.com/Hi9841/trit/tree/c3917e69568998efc54ad50e3956b5306e089aa8) | `trit` | [90 speech recognition models](https://hi9841.github.io/trit/models/) plus Cohere Transcribe 2.0 and Nano | CPU or [GPU](https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#gpu) on supported models |
| [Candle](https://github.com/huggingface/candle/tree/e3e84bdddd7166561f862054a54a82fa49bde1b8) | `st-candle-whisper` | 15 Whisper and Distil-Whisper checkpoints | CPU or a CUDA / Metal build |
| [Candle Voxtral](https://github.com/huggingface/candle/tree/e3e84bdddd7166561f862054a54a82fa49bde1b8/candle-examples/examples/voxtral) | `st-candle-voxtral` | [Voxtral Mini 3B](https://huggingface.co/mistralai/Voxtral-Mini-3B-2507) · 9.37 GB · English transcription | CPU or a CUDA build |
| [Kyutai STT](https://github.com/kyutai-labs/delayed-streams-modeling/tree/4c4f65e147df056adf3346290d64c7b9649b18c9/stt-rs) | `st-kyutai` | Kyutai STT 1B (English and French) and 2.6B (English) | CPU or a CUDA / Metal build |

Each build produces a standalone executable. Cargo and the compiler are build tools only. Speech Translate launches the selected helper as a child process, so model weights and inference dependencies stay outside the desktop app. Rebuilding or removing a helper leaves downloaded checkpoints in place.

Candle's [Voxtral example](https://github.com/huggingface/candle/blob/e3e84bdddd7166561f862054a54a82fa49bde1b8/candle-examples/examples/voxtral/model.rs) uses a fixed English prompt. It runs separately from Whisper. Kyutai uses the upstream `kyutai-stt-rs` crate and its pinned Moshi dependency. Enable word timestamps in the speech profile to retain individual word boundaries. The helper subtracts the model's silence padding from those times.

Windows executables have the additional `.exe` suffix. Import only software you trust. Import copies the executable to `<runtimes>/rust-asr/<name>/`. Put any required supporting libraries beside it. **System** mode searches PATH and **Auto** checks the app folder first. Rescan the runtime list after installing a tool manually. Model downloads go to the configured Models folder. Each catalog entry has its own folder, including entries using the same checkpoint with different engines.

### Live output

With rolling previews enabled in **Settings → Transcription**, these command-line engines load model weights on each invocation. Final segments take priority and newer previews replace pending previews. Check inference time on Live. If previews fall behind, try a smaller model, a longer preview interval or completed segments only. [Trit](https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#gpu) can use the CPU for short clips even with GPU selected.

The app passes temporary mono 16 kHz WAV files to local tools. Kyutai resamples internally and detects the language automatically. Most engines return one cue per segment. Candle Whisper also reports time ranges. Choose a separate translation provider for translation.

## Manual builds

Run the following commands from the Speech Translate checkout. The extra builds are independent of the desktop workspace. For the smallest English setup, start with Trit and Moonshine Tiny.

### Trit and Qwen ASR

Use a compatible [Qwen ASR release](https://github.com/huanglizhuo/QwenASR/releases) with the `-d`, `-i` and `--silent` options. Build the tested Trit revision with Cargo.

```sh
cargo install --git https://github.com/Hi9841/trit --rev c3917e69568998efc54ad50e3956b5306e089aa8 --bin trit --no-default-features
```

The pinned [Trit license](https://github.com/Hi9841/trit/blob/c3917e69568998efc54ad50e3956b5306e089aa8/LICENSE) is MIT. Check the license of any other revision and the model cards for the weights you use.

### Qwen3-ASR helper

```sh
cargo build --release --locked --manifest-path runtimes/qwen3-asr/Cargo.toml
```

Import `runtimes/qwen3-asr/target/release/st-qwen3-asr`. On supported systems append `--features cuda` or `--features metal` to the build command and select GPU in the profile. This helper uses the [qwen3-asr 0.2.2 crate](https://docs.rs/qwen3-asr/0.2.2/qwen3_asr/). It reads a compatible `tokenizer.json` or prepares it from the official vocabulary and merges on first use. The [Second State runtime](https://github.com/second-state/qwen3_asr_rs) uses a different command interface and LibTorch or MLX. It cannot be imported as `st-qwen3-asr`.

### Candle Whisper, Voxtral and Kyutai STT

The upstream example programs normally fetch weights themselves. The Rust preparation tool adds a separate Cargo target that reads the model directory supplied by Speech Translate. Run it against a fresh checkout of the indicated revision.

```sh
git clone https://github.com/huggingface/candle target/source-whisper
git -C target/source-whisper checkout e3e84bdddd7166561f862054a54a82fa49bde1b8
cargo run --locked -p st-models --example prepare_speech -- whisper target/source-whisper
cargo build --release --manifest-path target/source-whisper/candle-examples/Cargo.toml --example st-candle-whisper --features symphonia

cargo run --locked -p st-models --example prepare_speech -- voxtral target/source-whisper
cargo build --release --manifest-path target/source-whisper/candle-examples/Cargo.toml --example st-candle-voxtral --features tekken,symphonia,rubato

git clone https://github.com/kyutai-labs/delayed-streams-modeling target/source-kyutai
git -C target/source-kyutai checkout 4c4f65e147df056adf3346290d64c7b9649b18c9
cargo run --locked -p st-models --example prepare_speech -- kyutai target/source-kyutai
cargo build --release --locked --manifest-path target/source-kyutai/stt-rs/Cargo.toml --bin st-kyutai
```

Import `st-candle-whisper` or `st-candle-voxtral` from `target/source-whisper/target/release/examples/`, or `target/source-kyutai/stt-rs/target/release/st-kyutai`. For a GPU build add the corresponding Cargo feature (`cuda` or `metal`). Keep `symphonia` enabled for Whisper. For Voxtral CUDA, use `tekken,symphonia,rubato,cuda`.

Kyutai uses CMake and a C++ compiler. On Windows, launch Speech Translate from the x64 Visual Studio developer shell with CMake and Ninja available on PATH. The in-app builder selects Ninja unless you have set a generator. For manual builds in PowerShell, set `$env:CMAKE_GENERATOR = "Ninja"`. Recent CMake versions may also require `$env:CMAKE_POLICY_VERSION_MINIMUM = "3.5"` for the bundled Opus build.

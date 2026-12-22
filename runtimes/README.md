# Local Rust speech runtimes

Open **Settings → Speech & ASR → Rust ASR**. Choose a model with **Use**, download its weights with **Get**, and import the matching executable. The selected model and its runtime must both be available before the profile appears in Live and Batch. Duplicate a profile to keep several configurations available.

| Runtime | Executable | Models in Speech Translate | Device selection |
| --- | --- | --- | --- |
| [Qwen ASR](https://github.com/huanglizhuo/QwenASR) | `qwen-asr` | Qwen3-ASR 0.6B and 1.7B | CPU |
| [Qwen3-ASR](https://github.com/alan890104/qwen3-asr-rs) | `st-qwen3-asr` | Qwen3-ASR 0.6B and 1.7B | CPU or a CUDA / Metal build |
| [Trit](https://github.com/Hi9841/trit/tree/c3917e69568998efc54ad50e3956b5306e089aa8) | `trit` | Parakeet Redux, Canary 1B v2, Moonshine Tiny, Whisper Tiny and Qwen3-ASR 0.6B | CPU in this integration |
| [Candle](https://github.com/huggingface/candle/tree/e3e84bdddd7166561f862054a54a82fa49bde1b8) | `st-candle-whisper` | Whisper Tiny | CPU or a CUDA / Metal build |
| [Kyutai STT](https://github.com/kyutai-labs/delayed-streams-modeling/tree/4c4f65e147df056adf3346290d64c7b9649b18c9/stt-rs) | `st-kyutai` | Kyutai STT 1B, English and French | CPU or a CUDA / Metal build |

Windows executables have the additional `.exe` suffix. Import only software you trust. Import copies the executable to `<runtimes>/rust-asr/<name>/`. Put any required supporting libraries beside it. **System** mode searches PATH and **Auto** checks the app folder first. Click **Check again** after installing a tool manually. Model downloads go to the configured Models folder. Each catalog entry has its own folder, including entries using the same checkpoint with different engines.

These integrations launch a process per completed speech segment. Each invocation loads its own weights. Large checkpoints can lag behind live speech, especially with short segments. Live uses completed segments, with no interim text. Choose a separate translation provider for translation. The app passes mono 16 kHz WAV audio to the runtime locally and removes the temporary input after inference. Kyutai resamples internally and detects English or French. Most engines return one cue per segment. Candle Whisper also reports time ranges.

## Install or build an executable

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

Import `runtimes/qwen3-asr/target/release/st-qwen3-asr`. On supported systems append `--features cuda` or `--features metal` to the build command and select Auto in the profile. This helper prepares the tokenizer from the official checkpoint files on first use.

### Candle Whisper and Kyutai STT

The upstream example programs normally fetch weights themselves. The preparation script adds a separate target that reads the model directory supplied by Speech Translate. Run it against a fresh checkout of the indicated revision. Python is only used to prepare the source.

```sh
git clone https://github.com/huggingface/candle target/source-whisper
git -C target/source-whisper checkout e3e84bdddd7166561f862054a54a82fa49bde1b8
python scripts/prepare_rust_asr.py whisper target/source-whisper
cargo build --release --manifest-path target/source-whisper/candle-examples/Cargo.toml --example st-candle-whisper --features symphonia

git clone https://github.com/kyutai-labs/delayed-streams-modeling target/source-kyutai
git -C target/source-kyutai checkout 4c4f65e147df056adf3346290d64c7b9649b18c9
python scripts/prepare_rust_asr.py kyutai target/source-kyutai
cargo build --release --manifest-path target/source-kyutai/stt-rs/Cargo.toml --bin st-kyutai
```

Import `target/source-whisper/target/release/examples/st-candle-whisper` or `target/source-kyutai/stt-rs/target/release/st-kyutai`. For a GPU build add the corresponding Cargo feature (`cuda` or `metal`). Keep `symphonia` enabled for Whisper.

Kyutai uses native build dependencies including CMake and a C++ compiler. On Windows, use the x64 Visual Studio developer shell with CMake and Ninja installed. If CMake cannot select a Visual Studio generator, set `$env:CMAKE_GENERATOR = "Ninja"` in that shell. Recent CMake versions may also require `$env:CMAKE_POLICY_VERSION_MINIMUM = "3.5"` for the bundled Opus build.

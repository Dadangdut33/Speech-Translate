# Local speech runtimes

1. Open **Settings → Speech & ASR** and choose **Qwen3-ASR**, **Candle**, **Kyutai** or **Trit**.
2. Select **Auto** or **App only** for managed runtimes and click **Install**. **Latest** selects the newest compatible pack. Choose **Download version** to select another compatible tag from the 100 most recent releases. This choice lasts until you quit or select Latest. Published pack versions can differ from the engine version. The project link leads to the upstream code and the archive link identifies the distributor. The app checks releases for this OS and processor, verifies the archive digest and registers the executable. Use **Setup Log** to follow progress. **Cancel** stops the current install.
3. Click **Get** on the model you want and **Use** to select it. Both the model and runtime must be available for the profile to appear in Live and Batch. Duplicate a profile to keep multiple configurations.

Use **Model recommendations** at the top of Speech & ASR to compare current free RAM and the selected source language with [Trit’s CPU measurements](https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#select-a-model) and [whisper.cpp memory estimates](https://github.com/ggml-org/whisper.cpp#memory-usage). Allow extra space for translation, long inputs and other applications. **View model** filters the catalog without changing your active profile. **Clear** restores the whole tab.

Trit and the alternate Qwen ASR CLI use upstream releases. The alternate CLI is available for Linux x64 and Apple Silicon. On Windows use the standard Qwen3-ASR runtime.

The release workflow builds CPU packs for Qwen3-ASR, Candle Whisper and Kyutai on Windows x64, Linux x64 and Apple Silicon. Draft assets become available to the installer only after publication. Until a compatible release exists, **Build** compiles the helper locally after confirmation. It needs Cargo, a native compiler, several GB of free space and an internet connection. Candle Whisper and Kyutai also need Git and Python 3. Kyutai needs CMake and a C++ compiler. On Windows start the app from an x64 Visual Studio developer shell for local builds.

Alternatively, use **Import** with a trusted runtime ZIP or executable. **Verify** checks the installed files, **Update** checks releases again, and removing the runtime leaves its models intact.

| Runtime | Executable | Models in Speech Translate | Device selection |
| --- | --- | --- | --- |
| [Qwen ASR](https://github.com/huanglizhuo/QwenASR) | `qwen-asr` | Qwen3-ASR 0.6B and 1.7B | CPU |
| [Qwen3-ASR](https://github.com/alan890104/qwen3-asr-rs) | `st-qwen3-asr` | Qwen3-ASR 0.6B and 1.7B | CPU or a CUDA / Metal build |
| [Trit](https://github.com/Hi9841/trit/tree/c3917e69568998efc54ad50e3956b5306e089aa8) | `trit` | [90 speech recognition models](https://hi9841.github.io/trit/models/) plus Cohere Transcribe 2.0 and Nano | CPU or [GPU](https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#gpu) on supported models |
| [Candle](https://github.com/huggingface/candle/tree/e3e84bdddd7166561f862054a54a82fa49bde1b8) | `st-candle-whisper` | 15 Whisper and Distil-Whisper checkpoints | CPU or a CUDA / Metal build |
| [Kyutai STT](https://github.com/kyutai-labs/delayed-streams-modeling/tree/4c4f65e147df056adf3346290d64c7b9649b18c9/stt-rs) | `st-kyutai` | Kyutai STT 1B (English and French) and 2.6B (English) | CPU or a CUDA / Metal build |

Windows executables have the additional `.exe` suffix. Import only software you trust. Import copies the executable to `<runtimes>/rust-asr/<name>/`. Put any required supporting libraries beside it. **System** mode searches PATH and **Auto** checks the app folder first. Rescan the runtime list after installing a tool manually. Model downloads go to the configured Models folder. Each catalog entry has its own folder, including entries using the same checkpoint with different engines.

These integrations launch a process per completed speech segment. Each invocation loads its own weights. Large checkpoints can lag behind live speech, especially with short segments. Live uses completed segments, with no interim text. Choose a separate translation provider for translation. The app passes mono 16 kHz WAV audio to the runtime locally and removes the temporary input after inference. Kyutai resamples internally and detects the language automatically. For the standard managed helpers choose CPU. Select GPU after importing a CUDA or Metal build. Older automatic profiles for these engines now start in CPU mode. Trit uses its own GPU selection and can still run parts of a model on the CPU. Most engines return one cue per segment. Candle Whisper also reports time ranges.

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

Import `runtimes/qwen3-asr/target/release/st-qwen3-asr`. On supported systems append `--features cuda` or `--features metal` to the build command and select GPU in the profile. This helper prepares the tokenizer from the official checkpoint files on first use.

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

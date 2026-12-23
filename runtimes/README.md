# Local speech runtimes

1. In **Settings → STT / ASR**, select the speech engine. Choose **Auto** or **App only** for managed runtimes.
2. **Install** downloads a compatible upstream release. **Latest** is the default. Use the version selector to pin a different release for this session. **Build** compiles whisper.cpp from pinned source with CMake, Git and a native compiler.
3. **Import** accepts a trusted HTTPS archive link (ZIP, TGZ or TAR.GZ). You can also browse for a local runtime. Imported executables run with your account permissions. Verify the publisher before importing.
4. Select **Get** to download weights and **Use** to select a model. **Add custom model** associates files with a compatible architecture on the current engine tab. For multi-file checkpoints, select the folder containing the weights, configuration and tokenizer.


### Kyutai STT

Open **Settings → STT / ASR → Kyutai** in a packaged release. CPU is the default. Select **Get** for [1B English/French](https://huggingface.co/kyutai/stt-1b-en_fr-candle) (2.36 GB) or [2.6B English](https://huggingface.co/kyutai/stt-2.6b-en-candle) (5.62 GB). Select **Use** to bind the model to the profile. The recognizer handles language selection.

| Platform | GPU setup |
| --- | --- |
| Windows x64 | **Install CUDA and use GPU** downloads about 490 MB. |
| Linux x64 | **Install CUDA and use GPU** downloads about 449 MB. |
| Apple Silicon | Select **GPU** for Metal. No additional download is needed. |

CUDA requires a current NVIDIA driver, `nvidia-smi` and compute capability 8.0 or newer on the first GPU. The app checks the GPU before downloading NVIDIA's [cuBLAS](https://pypi.org/project/nvidia-cublas-cu12/12.6.4.1/) and [cuRAND](https://pypi.org/project/nvidia-curand-cu12/10.3.7.77/) packages. It verifies their SHA-256 hashes, extracts three libraries and tests a GPU calculation before enabling the selected profile. Python and the CUDA Toolkit are unnecessary for end users. These libraries stay in `<runtimes>/kyutai/cuda-12.6.3` so other engines can use different versions.

**Auto** tries the installed GPU backend and falls back to CPU. **GPU** reports an error if acceleration fails. **CPU** always uses the CPU. Large models can take longer than real time on CPU. If live previews lag, transcribe only completed segments.

The bundled worker follows [Kyutai’s Rust implementation](https://github.com/kyutai-labs/delayed-streams-modeling/tree/4c4f65e147df056adf3346290d64c7b9649b18c9/stt-rs). It keeps weights loaded between requests and honors the ASR idle timeout in **Performance**. Each preview or completed segment is a separate audio window. The worker resets the decoder between windows to avoid repeating overlapping audio.

#### Building Kyutai from source

Install Rust, CMake, a C++ compiler and Python 3. On Windows use an x64 Visual Studio 2022 developer shell with Ninja on PATH. Run from the repository root.

```sh
python scripts/build_kyutai.py target/debug
```

On Apple Silicon the same command enables Metal. For Windows or Linux x64 with the CUDA 12.6 toolkit installed, append `--cuda` to build both workers. Replace `target/debug` with the directory containing the installed desktop executable for a release or Cargo installation. Keep the executables together. The app only starts its sibling binaries and ignores PATH for Kyutai.

### Trit and Qwen ASR CLI

Install [Trit](https://github.com/Hi9841/trit/releases) for Windows x64, Linux x64 or ARM64, or Apple Silicon. The Trit tab includes Qwen3-ASR 0.6B and quantized 0.6B and 1.7B checkpoints. Linux x64 and Apple Silicon also have a separate CPU-only [Qwen ASR CLI](https://github.com/huanglizhuo/QwenASR/releases) tab.

Trit's official builds include [GPU support](https://github.com/Hi9841/trit/blob/v0.29.0/docs/reference.md#gpu). Select GPU in your profile. Trit chooses the graphics backend. Short clips and some model operations can still run on CPU. For a manual build, keep the default Cargo features enabled.

Speech Translate runs these tools as child processes with temporary mono 16 kHz WAV files. Each call loads model weights. If live previews fall behind, use a smaller model, increase the preview interval or request completed segments only.

**System** searches PATH and **Auto** checks the app folder first. Rescan after installing a tool manually. Import copies the executable to `<runtimes>/rust-asr/<name>/`. Keep supporting libraries beside it. Model downloads go to the configured Models folder.

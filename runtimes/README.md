# About runtimes

In order to use the feature of the app you must first install a runtime, create a profile, and then install a model for it. That is all you have to do actually.

## Offline translation

Offline translation can be done with either of these:

1. **Offline NMT** (Neural Machine Translation) uses ONNX Runtime to run models locally.
2. **Argos Translate** uses a Python runtime to run argos translate locally. It supports many language pairs, but each pack translates in one direction only.
3. **LibreTranslate** is a self-hosted version of argos translate server that can be installed on your local network.

### Offline NMT

Offline translation uses ONNX Runtime to run models locally. The app manages the runtime and model downloads. You can also import a compatible runtime or model from a trusted HTTPS archive link or browse for a local folder.

To add a compatible checkpoint, choose **Import model** and match the architecture and language direction. Paste a Hugging Face repository and click **Fetch info**, or select a local folder. The export must include `config.json`, `tokenizer.json`, `encoder_model_quantized.onnx` and `decoder_model_quantized.onnx`. The two graphs can be in an `onnx` subfolder. You may need to download older models again to get both graphs.

### Argos Translate

Open **Settings → Translation → Argos Translate**. **Install runtime** uses the latest stable Argos release by default. To pin a release, choose it in the version list and click **Install runtime** or **Switch version**. The app verifies the new environment before activating it.

**Check versions** refreshes the list of Argos releases and checks for updates to the app’s private copy of uv. Choose **Update uv** to update just that copy. Choose **Update Argos** with **Latest** selected to upgrade Argos. Checking for updates leaves your installation unchanged.

The pack table follows the installed Argos version. For downloads, Speech Translate treats the target version in the [Argos package index](https://github.com/argosopentech/argospm-index) as a minimum. Installed packs use the target recorded in their own metadata, which can differ from the index. Packs without a target remain available. Switching versions keeps existing packs on disk. If a pack needs a newer runtime, switch back to use it again or download a compatible replacement when available. **Download selected** skips up-to-date packs and asks before replacing installed files.

For a pair without a direct pack, install both directions through English and select the desired source and target in Live Transcribe. For example, Japanese to Indonesian uses Japanese to English and English to Indonesian. It might add a slight delay, but it works offline. 

### LibreTranslate

You will need to setup libretranslate by your own (or you can also use a public instance). You can do it by following the instructions on their [GitHub repository](https://github.com/LibreTranslate/LibreTranslate).

After setting it up, you can use it by setting the parameter to connect to your local instance of libretranslate.

## Local speech runtimes

1. In **Settings → STT / ASR**, select the speech engine. Choose **Auto** or **App only** for managed runtimes.
2. **Install** downloads a compatible upstream release runtime. **Latest** is the default. Use the version selector to pin a different release for this session.
3. **Import** accepts a trusted HTTPS archive link (ZIP, TGZ or TAR.GZ). You can also browse for a local runtime. Imported executables run with your account permissions. Verify the publisher before importing.
4. After you install or import runtime, create a profile and select a model. The app downloads the model to the configured Models folder. You can also import a model from a trusted HTTPS archive link or browse for a local model.
5. To tune a profile, choose **Supported options**, enter the arguments and click **Save Profile**. See [ASR profile options](../docs/ASR_ARGUMENTS.md) for examples and model-specific limits.

### Text-to-speech / speech-to-speech

In **Settings → TTS / S2S**, choose a voice trained for the language you want to hear. Test the same sentence at normal speed when comparing settings.

- **Piper and Kokoro** share a phonemizer setting on each profile. A phonemizer converts spelling into speech sounds. On Windows, install the eSpeak NG pack in the engine's runtime section. On Linux or macOS, install eSpeak NG with your package manager and use automatic runtime resolution, or browse to the executable. **Automatic** uses built-in rules when eSpeak NG is unavailable and for some scripts. Those rules provide approximate pronunciation. Choose **eSpeak NG only** to catch setup failures.
- **Piper** reads the pronunciation method, speaker list and inference settings from the voice's companion `.onnx.json`. Keep model defaults enabled initially. Adjust the sentence pause separately. Text models bypass eSpeak NG.
- **Kokoro** can switch speakers when the preview or live language changes. Turn off automatic speaker matching to keep a particular voice. For Dutch, choose a Dutch Piper or Pocket TTS model.
- **Pocket TTS** uses its own pronunciation system. Try the recommended voice for the model, then adjust one generation setting at a time. Use **Reset defaults** to return to model settings. Playback speed also changes pitch for this engine.

## Automatic Speech Recognition (ASR) / Speech-to-text (STT)

### Whisper.cpp

Open **Settings → STT / ASR → whisper.cpp**.

Install the runtime, create profiles and select models.

### ONNX speech recognition

Under **Settings → STT / ASR → ONNX**, select the runtime in the **profile**. The runtime card above it manages downloads. Speech recognition needs a Sherpa decoder to turn audio into model inputs and results into text.

- **Sherpa ONNX (CPU)** includes its own runtime and works by itself.
- **ONNX Runtime (CPU)** and **ONNX Runtime (GPU)** use the selected shared library with a Sherpa decoder. An existing Sherpa CPU, CUDA 12 or CUDA 13 installation supplies the decoder. If none is installed, choose **Install decoder** in the profile.
- The managed **ONNX Runtime (GPU)** pack includes private CUDA 12 and cuDNN libraries on Windows and Linux x64. You still need a compatible NVIDIA driver. Use **Repair** if an older GPU installation lacks these libraries. Selecting a standalone Sherpa CUDA build uses that build's own dependencies.

**Model warming** follows the selected live profile. Whisper Server and Kyutai keep their workers loaded. Trit can prepare its mapped weight cache unless you use `--no-cache`. ONNX reads the model files into the operating system cache. Trit and Sherpa still start a process per segment, so compare CPU and GPU with a short recording before choosing a live profile.

### Kyutai STT

Open **Settings → STT / ASR → Kyutai** in a packaged release. CPU is the default. Select **Get** for [1B English/French](https://huggingface.co/kyutai/stt-1b-en_fr-candle) (2.36 GB) or [2.6B English](https://huggingface.co/kyutai/stt-2.6b-en-candle) (5.62 GB). Select **Use** to bind the model to the profile. The recognizer handles language selection.

| Platform | GPU setup |
| --- | --- |
| Windows x64 | **Install CUDA and use GPU** downloads about 490 MB. |
| Linux x64 | **Install CUDA and use GPU** downloads about 449 MB. |
| Apple Silicon | Select **GPU** for Metal. No additional download is needed. |

CUDA requires a current NVIDIA driver, `nvidia-smi` and compute capability 8.0 or newer on the first GPU. The app checks the GPU before downloading NVIDIA's [cuBLAS](https://pypi.org/project/nvidia-cublas-cu12/12.6.4.1/) and [cuRAND](https://pypi.org/project/nvidia-curand-cu12/10.3.7.77/) packages. It verifies their SHA-256 hashes, extracts three libraries and tests a GPU calculation before enabling the selected profile. Python and the CUDA Toolkit are unnecessary for end users. These libraries stay in `<runtimes>/kyutai/cuda-12.6.3` so other engines can use different versions.

Select **CPU** or **GPU** for each Kyutai profile. If GPU acceleration fails, the app reports the error and keeps the selected device. Large models can take longer than real time on CPU. If live previews lag, transcribe only completed segments.

The bundled worker follows [Kyutai’s Rust implementation](https://github.com/kyutai-labs/delayed-streams-modeling/tree/4c4f65e147df056adf3346290d64c7b9649b18c9/stt-rs). It keeps weights loaded between requests and honors the ASR idle timeout in **Performance**. Each preview or completed segment is a separate audio window. The worker resets the decoder between windows to avoid repeating overlapping audio.

#### Building Kyutai from source

Packaged releases include the Kyutai workers. On Windows and Linux x64, select **Install CUDA** during setup or **Install CUDA and use GPU** in Settings to download the runtime libraries and test your GPU.

For local builds, install Rust, Python 3.11 or newer, CMake and a C++ compiler. On Windows install Visual Studio C++ Build Tools with CMake and Ninja. Run one of these commands from the repository root.

```sh
# Build the desktop release and stage the workers together
python scripts/build_local.py release --locked --zip

# Add workers beside a development build made with Cargo
python scripts/build_local.py dev-kyutai
```

On Windows, append `--installer` to the release command to build an installer with Inno Setup. For an existing Cargo release build, use `dev-kyutai --release`. Cargo alone skips the workers. Keep them beside the desktop executable.

On Windows and Linux x64 both commands build CPU and CUDA workers by default. If CUDA 12.6 is unavailable, the build downloads about 750 MB of checksum-verified tools into `runtimes/kyutai/target/cuda-12.6.3`. With Visual Studio 2026, the CUDA compiler uses private Visual Studio 2022 standard library headers. These downloads leave the system toolchain unchanged. Pass `--cpu-only` to skip CUDA. On Apple Silicon the worker uses Metal.

### Trit and Qwen ASR

Install [Trit](https://github.com/Hi9841/trit/releases) for Windows x64, Linux x64 or ARM64, or Apple Silicon. The Trit tab includes Qwen3-ASR 0.6B and quantized 0.6B and 1.7B checkpoints. Linux x64 and Apple Silicon also have a separate CPU-only [Qwen ASR](https://github.com/huanglizhuo/QwenASR/releases) tab.

Trit's official builds include [GPU support](https://github.com/Hi9841/trit/blob/v0.29.0/docs/reference.md#gpu). Select GPU in your profile. Trit chooses the graphics backend. Short clips and some model operations can still run on CPU. For a manual build, keep the default Cargo features enabled.

Speech Translate runs these tools as child processes with temporary mono 16 kHz WAV files. Each call loads model weights. If live previews fall behind, use a smaller model, increase the preview interval or request completed segments only.

**System** searches PATH and **Auto** checks the app folder first. Rescan after installing a tool manually. Import copies the executable to `<runtimes>/rust-asr/<name>/`. Keep supporting libraries beside it. Model downloads go to the configured Models folder.

<p align="center">
    <img src="assets/icon.png" width="180px" alt="Speech-Translate v2 Logo">
</p>

<h1 align="center">Speech-Translate v2 (Rust + GPUI)</h1>

<p align="center">
    Native, GPU-accelerated real-time speech transcription, translation, speaker diarization, Speech-to-Speech, and subtitle realignment built with <strong>Rust</strong>, <strong>GPUI</strong>, and a <strong>Fluent Design</strong> UI inspired by PyQt-Fluent-Widgets.
</p>

---

## Highlights (v2 Rewrite)

- **Fluent Design Desktop UI (120 FPS GPUI)**: WinUI 3 / `PyQt-Fluent-Widgets`-inspired NavigationView, SettingCards, Dark/Light themes, and frameless transparent floating Subtitle Overlays across **Windows, Linux, and macOS**.
- **100% Transparent Model Hub & Named Profiles**: Inspect, modify, download (resumable + SHA-256 verified), delete, or add custom local/HuggingFace/Cloud models (`user_models.json`), and switch named presets (`profiles.json`) in one click or via IPC.
- **Multi-Model Local & Cloud ASR (Beyond Whisper)**:
  - **Local `whisper.cpp` (GGML)**: Tiny → Large-v3-Turbo, Distil-Large-v3, Q4/Q5/Q8 quantized models (CPU / Vulkan / CUDA / Metal) (`#43`, `#97`).
  - **[Kyutai STT](runtimes/README.md#kyutai-stt)** ships with CPU support in desktop packages. Download an English or English/French model separately. Enable NVIDIA CUDA on Windows or Linux x64, or select Metal on Apple Silicon.
  - **[Trit](runtimes/README.md)** includes Qwen3-ASR in **Settings → STT / ASR**. Install an upstream binary or import a trusted runtime. Download weights or add a custom model on the corresponding tab.
  - **Local ONNX speech recognition** uses the [upstream sherpa-onnx releases](https://github.com/k2-fsa/sherpa-onnx/releases) for Parakeet TDT, Canary Flash, Moonshine, SenseVoice, Zipformer, NeMo CTC and Paraformer. Under **Settings → STT / ASR → ONNX**, install a Sherpa ONNX pack, select its compute device and download a matching model. Shared Microsoft ONNX Runtime libraries alone do not include the speech decoder.
    - Windows and Linux x64 offer CPU and NVIDIA CUDA 12 or 13. For NVIDIA, install the matching CUDA runtime, cuBLAS, cuFFT and cuDNN 9 separately. macOS uses one pack for CPU and Core ML. DirectML (Windows) and OpenVINO GPU (Windows/Linux x64) require importing a compatible sherpa-onnx build with its provider libraries.
    - For custom models, choose an offline Sherpa ONNX export matching the template. Include `tokens.txt` and one file per graph. Use **Fetch info** to check a Hugging Face repository or select a local model folder.
  - **Other ONNX models** include Silero VAD, Wav2Vec2/CTC forced alignment, Pyannote/WeSpeaker diarization, offline NLLB/Opus-MT translation, Kokoro-82M and Piper TTS.
  - **Cloud & Remote**: Groq, OpenAI, Deepgram, AssemblyAI, and **Custom OpenAI-Compatible URLs** (Google Colab / self-hosted WhisperX, `#79`).
- **Expanded Translators**: Google, **DeepL (Free/Pro)** (`#74`, `#86`), **Yandex** (`#74`), LibreTranslate, MyMemory, OpenAI-compatible LLMs (OpenAI / Gemini / Claude / Ollama), and Offline ONNX NMT.
- **Live inputs** include microphone, system audio and **Both**. Choose a microphone and a loopback device on the Transcribe page, then select **Both** to mix them into one transcript. Use headphones to keep speaker audio from reaching the microphone twice. On Linux and macOS, choose a monitor or virtual loopback input.
- **Settings → General → Confirm before transcription** is on by default for Transcribe, Quick Control and the overlay. Existing preferences are preserved. Stop, hotkeys and IPC remain immediate.
- **Dictate** sends completed speech to a text field or copies the latest result. On Transcribe, open Dictate, choose Transcript or Translation, select Type at cursor or Copy, then click Arm Dictate. Enable translation first for translated output. Start capture and click the intended field before speaking. Typing checks focus before and after recognition. Changing the destination can disarm Dictate, and pausing or stopping capture always disarms it. Use Copy on Wayland. X11 typing uses xdotool, and macOS typing needs Accessibility and System Events access.
- **Settings → Filters → Profiles** assigns filter lists to each speech profile for live and batch transcription. Clear a profile’s checkboxes to leave its text unfiltered by those lists.
- **Hub and Batch Process** let you drop files into either view, edit titles and tags, and choose tasks and output formats per media file. Originals stay in place unless you choose to work from a copy.
- **Subtitle Editor** supports silent playback, independent subtitle tracks, timing tools and a resizable waveform timeline. Press Space to play or pause and S to stop. Use Left and Right to step 100 ms, or hold Shift to jump between cues. Drag either cue edge or press I and O to set the selected cue’s start and end at the playhead. Hold Ctrl (Cmd on macOS) while scrolling over the timeline to zoom around the pointer, or use the modifier with `+`, `-` or `0` to zoom in, zoom out or fit.
- **Video preview** opens its settings on right-click or via the gear. Choose Draft, Balanced, High or Original resolution and 5, 10, 20 or Original fps. Original uses the reported average frame rate for variable-rate media. Enable the video opacity slider to dim footage independently of the subtitles. Toggle video, captions, the caption background and statistics separately. Press F11 for fullscreen and Esc to return. These settings only affect the viewer.
- **Tracks** shows the linked translation beneath its parent. Focus either row to rename it or edit a cue. Copy the translation to an independent track for separate timing and styling.
- **Media tools** in portable releases include FFmpeg and ffprobe in `media-tools` for video preview, thumbnails and audio stream selection. Development builds also search PATH. To build the bundled tools locally, run `bash scripts/bundle-media-tools.sh target/debug` with a C toolchain, Make, NASM (x86), curl and tar installed. Use MSYS2 UCRT64 on Windows.
- **Deliver** queues snapshots of the active track in SRT, VTT, ASS, LRC, TXT, CSV, TSV or JSON. ASS keeps font, outline, shadow, colors, emphasis and position. WebVTT carries basic emphasis and placement. SRT, LRC, TXT, CSV and TSV omit styles. Choose JSON or Save to retain all editable tracks.
- **Cross-Platform Audio & OPUS**: Native Windows WASAPI loopback (`#87`), Linux PipeWire/PulseAudio `.monitor`, macOS CoreAudio, strict 512-sample framed VAD (`#96`), and native/FFmpeg `.opus` & video decoding (`#70`).
- **Hardware Telemetry (`#81`)**: Live status bar pill and Telemetry page showing active GPU/VRAM/Compute utilization and real-time RTF speed.
- **Global Hotkeys (`#85`), IPC & `stctl` CLI**: Cross-platform global shortcuts (including Clear Subtitles), Named Pipe / Unix Socket JSON-RPC IPC, `stctl` CLI, and built-in **OBS Browser Source** live caption bridge.

---

## Install and update

Download the [latest published release](https://github.com/Dadangdut33/Speech-Translate/releases). On Windows x64, use the setup executable for in-app upgrades. Portable archives include the desktop app, CLI, worker and media tools. Keep these files together.

In **About**, select **Check for Updates** to see the latest release notes. Installed Windows builds offer **Download update** when GitHub provides a matching installer and SHA-256 digest. After verification, choose **Upgrade now** to run setup and restart the app. A subsequent check reuses the verified installer in the configured cache. On Linux, macOS, Windows portable builds or releases without a verifiable installer, choose **Open release page**. Stable builds skip prereleases.

### Install with pipx or run with uvx

Starting with the next v2 release, the [release notes](https://github.com/Dadangdut33/Speech-Translate/releases) include ready-to-copy commands for each platform. These use the wheel attached to that release. No Rust compiler or separate FFmpeg install is required. Python 3.9+ runs a small launcher for the native app.

| System | Choose the wheel ending in |
| --- | --- |
| Windows x64 | `win_amd64.whl` |
| Linux x64 with glibc | `linux_x86_64.whl` |
| macOS 14+ on Apple silicon | `macosx_14_0_arm64.whl` |

Copy the matching wheel link from the release, or download the wheel and use its local path. Replace `WHEEL_URL_OR_PATH` in one of the examples below.

**Install once** with [pipx](https://pipx.pypa.io/stable/docs/).

```sh
pipx install "WHEEL_URL_OR_PATH"
speech-translate
stctl status
```

**Run on demand** with [uvx](https://docs.astral.sh/uv/guides/tools/).

```sh
uvx --from "WHEEL_URL_OR_PATH" speech-translate
```

For a persistent uv installation, use `uv tool install "WHEEL_URL_OR_PATH"`. To update, close the app and run the install command again with `--force` and the new wheel. For uvx, use the new release URL. The wheels are distributed on GitHub Releases.

### Install from Git with Cargo

With stable Rust and the [platform build dependencies](.github/workflows/release.yml) installed, [Cargo](https://doc.rust-lang.org/cargo/commands/cargo-install.html) can build all three executables from the `v2` branch. Add Cargo’s bin directory to your PATH. For video preview, thumbnails and audio stream selection, make `ffmpeg` and `ffprobe` available on PATH.

```sh
cargo install --locked --git https://github.com/Dadangdut33/Speech-Translate.git --branch v2 st-app st-cli st-worker
speech-translate
```

For a specific v2 release, replace `--branch v2` with the published tag, for example `--tag v2.1.0`. To uninstall, run `cargo uninstall st-app st-cli st-worker`.

### Preparing a release

1. Add a section at the top of [assets/changelog.txt](assets/changelog.txt) with a heading such as `[V2.1.0 Faster playback]` and one dash-prefixed bullet per user-visible change. Keep the workspace version and lockfile in sync for Cargo installs. Match the tag exactly, including prerelease suffixes. The app embeds this file for offline viewing and ships a copy in the assets folder.
2. Push the corresponding tag, such as `v2.1.0` or `v2.1.0-beta.1`. The [release workflow](.github/workflows/release.yml) builds the Windows installer, portable archives and platform wheels.
3. Review the **draft** before publishing. The [generator](scripts/generate_release_notes.py) uses the matching changelog section, or recent feature and fix summaries if it is missing. It adds a comparison link, installation commands, download sizes and SHA-256 checksums. The draft also includes the full changelog.

## Workspace Structure

```text
crates/
├── st-core       # Canonical Transcript, Transparent ModelSpec, Profiles, Config, Filters, Subtitles I/O
├── st-models     # Curated + User Model Registry, Resumable SHA-256 Downloader, GPU/VRAM Telemetry
├── st-audio      # CPAL Mic & Loopback Capture, 512-sample VAD, Symphonia+OPUS Decoder, Playback
├── st-asr        # whisper.cpp runtime integration, ONNX Multi-Model ASR, Cloud ASR, Online Diarizer
├── st-translate  # Google, DeepL, Yandex, LibreTranslate, MyMemory, LLM & Offline NMT
├── st-tts        # Kokoro-82M, Piper, Cloud TTS & Speech-to-Speech Routing
├── st-ipc        # Local Socket JSON-RPC 2.0 Server/Client + OBS Browser Source SSE Bridge
├── st-hotkeys    # Cross-Platform Global Keyboard Shortcuts
├── st-ui         # Fluent Design System (st-fluent), 7 App Pages & Transparent Subtitle Overlays
├── st-app        # GPUI Desktop Binary (`speech-translate`)
└── st-cli        # Companion IPC & Model CLI (`stctl`)
```

---

## Quick Start (Development)

```bash
# Run the Fluent GPUI desktop app (base fast dev build)
cargo run -p st-app

# Build the desktop app, companion CLI and worker together
cargo build -p st-app -p st-cli -p st-worker

# Run unit tests across the workspace
cargo test --workspace --lib

# Control a running instance from the terminal via IPC
cargo run -p st-cli -- status
cargo run -p st-cli -- clear-subtitles
cargo run -p st-cli -- profile list
cargo run -p st-cli -- model list
```

For source builds, [build the Kyutai workers](runtimes/README.md#building-kyutai-from-source) next to the app to enable the Kyutai tab. The main Cargo workspace excludes these native dependencies.

### Local whisper.cpp setup

The app uses your OS interface font by default. Choose any installed family in **Settings → Appearance → Interface font**. Segoe UI is not bundled. If the chosen font is unavailable, the app uses the system default. Subtitle styles retain their own font choices.

The default desktop build uses external whisper.cpp executables. You can change or update the runtime without rebuilding the app.

1. Open **Settings → STT / ASR → whisper.cpp** and install or build a compatible CPU or GPU runtime. See [local runtime setup](runtimes/README.md) for compiler requirements and import options. If you already have a system installation, select the system runtime mode and make sure `whisper-cli` is on your PATH.
2. Download a compatible GGML model and select it in the transcription settings. Whisper profiles that used Auto now prefer GPU. Explicit CPU profiles keep their selection.
3. Choose the device in your ASR profile. When available, the app uses `whisper-server` to keep the model loaded between requests. It can fall back to `whisper-cli`.

The optional Cargo features `whisper-vulkan`, `whisper-cuda` and `whisper-metal` compile an embedded backend for developers. Leave them off for the managed runtime workflow.

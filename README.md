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
  - **Local ONNX (`ort`)**: NVIDIA Parakeet TDT, Canary, Moonshine, FunASR SenseVoice, Streaming Zipformer, Silero VAD, Wav2Vec2/CTC Forced Alignment (`#38`, `#86`), Pyannote/WeSpeaker Diarization (`#72`, `#94`), Offline NLLB/Opus-MT NMT, Kokoro-82M & Piper TTS (`#65`).
  - **Cloud & Remote**: Groq, OpenAI, Deepgram, AssemblyAI, and **Custom OpenAI-Compatible URLs** (Google Colab / self-hosted WhisperX, `#79`).
- **Expanded Translators**: Google, **DeepL (Free/Pro)** (`#74`, `#86`), **Yandex** (`#74`), LibreTranslate, MyMemory, OpenAI-compatible LLMs (OpenAI / Gemini / Claude / Ollama), and Offline ONNX NMT.
- **Live inputs** include microphone, system audio and **Both**. Choose a microphone and a loopback device on the Transcribe page, then select **Both** to mix them into one transcript. Use headphones to keep speaker audio from reaching the microphone twice. On Linux and macOS, choose a monitor or virtual loopback input.
- **Settings → General → Confirm before transcription** adds a review step to the Transcribe, Quick Control and overlay buttons. Stop, hotkeys and IPC remain immediate.
- **Settings → Filters → Profiles** assigns filter lists to each speech profile for live and batch transcription. Clear a profile’s checkboxes to leave its text unfiltered by those lists.
- **Hub and Batch Process** let you drop files into either view, edit titles and tags, and choose tasks and output formats per media file. Originals stay in place unless you choose to work from a copy.
- **Subtitle Editor** supports silent playback, independent subtitle tracks, timing tools and a resizable waveform timeline. Press Space to play or pause and S to stop. Use Left and Right to step 100 ms, or hold Shift to jump between cues. Drag either cue edge or press I and O to set the selected cue’s start and end at the playhead. Hold Ctrl (Cmd on macOS) while scrolling over the timeline to zoom around the pointer, or use the modifier with `+`, `-` or `0` to zoom in, zoom out or fit.
- **Video preview** opens its settings on right-click or via the gear. Choose Draft, Balanced or High and 5, 10 or 20 fps. These settings only affect the viewer. Toggle captions and the resolution readout independently.
- **Media tools** in portable releases include FFmpeg and ffprobe in `media-tools` for video preview, thumbnails and audio stream selection. Development builds also search PATH. To build the bundled tools locally, run `bash scripts/bundle-media-tools.sh target/debug` with a C toolchain, Make, NASM (x86), curl and tar installed. Use MSYS2 UCRT64 on Windows.
- **Deliver** queues snapshots of the active track in SRT, VTT, ASS, LRC, TXT, CSV, TSV or JSON. Choose JSON or Save to retain all tracks.
- **Cross-Platform Audio & OPUS**: Native Windows WASAPI loopback (`#87`), Linux PipeWire/PulseAudio `.monitor`, macOS CoreAudio, strict 512-sample framed VAD (`#96`), and native/FFmpeg `.opus` & video decoding (`#70`).
- **Hardware Telemetry (`#81`)**: Live status bar pill and Telemetry page showing active GPU/VRAM/Compute utilization and real-time RTF speed.
- **Global Hotkeys (`#85`), IPC & `stctl` CLI**: Cross-platform global shortcuts (including Clear Subtitles), Named Pipe / Unix Socket JSON-RPC IPC, `stctl` CLI, and built-in **OBS Browser Source** live caption bridge.

---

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

### Local whisper.cpp setup

The default desktop build uses external whisper.cpp executables. You can change or update the runtime without rebuilding the app.

1. Open **Settings → Performance → Managed Model Runtimes** and install the appropriate CPU or GPU runtime pack for your platform. If you already have a system installation, select the system runtime mode and make sure `whisper-cli` is on your PATH.
2. Download a compatible GGML model and select it in the transcription settings. The runtime and model are separate downloads.
3. Choose the device in your ASR profile. When available, the app uses `whisper-server` to keep the model loaded between requests. It can fall back to `whisper-cli`.

The optional Cargo features `whisper-vulkan`, `whisper-cuda` and `whisper-metal` compile an embedded backend for developers. Leave them off for the managed runtime workflow.

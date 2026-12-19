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
- **Hub and Batch Process** let you drop files into either view, edit titles and tags, and choose tasks and output formats per media file. Originals stay in place unless you choose to work from a copy.
- **Subtitle Editor** supports silent playback, independent subtitle tracks, timing tools and a resizable waveform timeline. Press Space to play or pause and S to stop. Use Left and Right to step 100 ms, or hold Shift to jump between cues. Drag either cue edge or press I and O to set the selected cue’s start and end at the playhead. Hold Ctrl (Cmd on macOS) while scrolling over the timeline to zoom around the pointer, or use the modifier with `+`, `-` or `0` to zoom in, zoom out or fit. Install `ffprobe` and `ffmpeg` on your PATH to switch audio streams.
- **Deliver** queues snapshots of the active track in SRT, VTT, ASS, LRC, TXT, CSV, TSV or JSON. Choose JSON or Save to Hub to retain all tracks.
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
├── st-asr        # whisper.cpp (whisper-rs), ONNX Multi-Model ASR, Cloud ASR, Online Diarizer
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

# Build with native whisper.cpp + Vulkan GPU acceleration (Windows/Linux)
cargo run -p st-app --features whisper-vulkan

# Build with native whisper.cpp + Metal GPU acceleration (macOS)
cargo run -p st-app --features whisper-metal

# Run unit tests across the workspace
cargo test --workspace --lib

# Control a running instance from the terminal via IPC
cargo run -p st-cli -- status
cargo run -p st-cli -- clear-subtitles
cargo run -p st-cli -- profile list
cargo run -p st-cli -- model list
```

# Architecture & Code Structure — Speech Translate v2 (Rust + GPUI)

This guide explains how **Speech Translate v2** is organized across crates and modules, how Rust + GPUI `0.3.0` maps to familiar component-based UI patterns (such as React), and where to add or edit code cleanly without re-creating monolith files.

---

## 1. Workspace Layering (Directed Acyclic Graph)

Dependencies flow strictly downward from desktop binaries to domain primitives:

```mermaid
flowchart TD
    APP["st-app (desktop entry + tray)"] --> UI["st-ui (GPUI 0.3 Fluent UI)"]
    CLI["st-cli (stctl IPC client)"] --> IPC["st-ipc (local socket + OBS HTTP)"]
    WRK["st-worker (isolated inference process)"] --> ASR["st-asr"]
    WRK --> TR["st-translate"]
    WRK --> TTS["st-tts"]
    UI --> ASR
    UI --> TR
    UI --> TTS
    UI --> AUDIO["st-audio"]
    UI --> IPC
    UI --> HK["st-hotkeys"]
    UI --> MODELS["st-models"]
    UI --> CORE["st-core"]
    UI --> FW["gpui-fluent-widgets (external crate)"]
    ASR --> AUDIO
    ASR --> MODELS
    ASR --> CORE
    TR --> CORE
    TTS --> AUDIO
    TTS --> MODELS
    TTS --> CORE
    MODELS --> CORE
    AUDIO --> CORE
```

| Crate | Responsibility |
| --- | --- |
| `st-core` | Pure domain model, storage, config, profiles, language cache, custom tasks, hallucination filters, subtitle import/export. Zero UI dependencies. |
| `st-models` | Model registry, HuggingFace/GitHub discovery, resumable SHA-256 downloader, managed runtime packs, hardware telemetry, worker memory policy. |
| `st-audio` | `cpal` mic/loopback capture, 512-sample VAD, preprocessing, Symphonia decoding, waveform peaks, sound cue playback. |
| `st-asr` | `whisper.cpp`, Sherpa ONNX, Trit/Qwen/Kyutai, Cloud OpenAI-compatible ASR, speaker diarization, batch runner. |
| `st-translate` | 39 free web providers, DeepL, LibreTranslate, OpenRouter/OpenAI-compatible LLMs, offline ONNX NMT, proxy routing. |
| `st-tts` | Local Kokoro, Piper and Pocket TTS, system voices, cloud TTS routing and preview audio. |
| `st-ipc` | Cross-platform local socket JSON-RPC IPC server/client and OBS Browser Source caption bridge. |
| `st-hotkeys` | Cross-platform global hotkey registration with IPC fallback (`stctl --action <name>`). |
| `st-ui` | GPUI `0.3.0` Fluent Design shell, reusable controls, `AppState`, secondary/modal windows, and all application pages. |
| `st-app` | Single-instance desktop binary (`speech-translate`), crash handler, system tray, CLI forwarding. |
| `st-cli` | Companion IPC automation CLI (`stctl`). |
| `st-worker` | Isolated inference worker binary managed by `WorkerManager`. |

---

## 2. React ↔ Rust + GPUI Mental Model

If you are coming from React, TypeScript, or another component framework, here is how each concept maps to `st-ui`:

| React Concept | Rust + GPUI `0.3.0` Equivalent in `st-ui` | Examples |
| --- | --- | --- |
| Stateless component (`props => JSX`) | Pure render function returning `Div` / `impl IntoElement`, or a `#[derive(IntoElement)]` `RenderOnce` struct | `fluent::controls::setting_card`, `fluent::slider::fluent_slider`, `pages::settings::translation::web_tab::render_web_tab` |
| Stateful component (`useState` / class) | GPUI `Entity<T>` implementing `Render` (survives frames; updates trigger `cx.notify()`) | `SpeechTranslateApp`, `FluentTextInput`, `SubtitleEditorWindow`, `SubtitleOverlayWindow`, `LangPickerWindow`, `OnboardingWindow` |
| Global store / Context (Zustand / Redux) | `Arc<Mutex<AppState>>` split across domain `impl AppState` submodules | `state/{types,editor,languages,audio,readiness,persistence,history,projects}.rs` |
| Custom hooks & effect controllers (`useXxx`) | Domain `impl SpeechTranslateApp` blocks & sibling `actions.rs` modules | `app_view/{startup,navigation,profiles,capture,live_pipeline,ipc_handler}.rs`, `pages/settings/speech_asr/actions.rs`, `pages/runtimes_ui/actions.rs` |
| Props object for large sub-components | Small borrowed context struct (`*Ctx<'a>`) instead of 15+ positional arguments | `DrawerCtx<'a>`, `MeterCtx<'a>`, `WebTabCtx<'a>`, `ApiTabCtx<'a>`, `EngineContext<'a>`, `StepEngineCtx<'a>` |
| Design system / UI kit (`components/`) | External `gpui-fluent-widgets` crate re-exported through thin `crates/st-ui/src/fluent/` facades | `theme`, `tooltip`, `controls`, `scrollbar`, `flags`, `slider`, `meters`, `setup_flow`, `icons`, `text_input`, `anim`, `columns` |
| Barrel file (`index.ts`) | Modern Rust 2024 facade file (`foo.rs` alongside `foo/` — no `mod.rs`) | `config.rs`, `profile.rs`, `runtimes.rs`, `web_free.rs`, `fluent.rs`, `state.rs`, `app_view.rs`, `settings.rs` |

### Why Modern Rust 2024 Facades (`foo.rs` + `foo/`)?

Rather than creating dozens of identically named `mod.rs` files, every multi-file module uses a path-matched sibling file as its public facade:

```text
src/
├── settings.rs              # Facade: declares submodules, re-exports, and top-level shell
└── settings/                # Focused implementation files
    ├── general.rs
    ├── transcription.rs
    ├── speech_asr.rs
    ├── speech_asr/
    │   ├── actions.rs
    │   └── preprocessing.rs
    ├── translation.rs
    ├── translation/
    │   ├── api_tab.rs
    │   ├── nmt_tab.rs
    │   └── web_tab.rs
    ├── hotkeys.rs
    ├── overlays.rs
    ├── ipc.rs
    ├── storage.rs
    └── diagnostics.rs
```

Callers import from the facade (for example `st_core::AppConfig` or `pages::settings::render_settings_page`), while contributors open the exact focused submodule they need.

---

## 3. Detailed Module Map

### `crates/st-core/src/`
- `config.rs` + `config/`:
  - `appearance.rs` — theme mode, overlay mode, animation config, subtitle alignment, overlay appearance/config.
  - `media.rs` — sound feedback, offline NMT settings, TTS studio settings, audio capture/VAD, S2S, diarization.
  - `network.rs` — `WebTranslatorsParams`, `ProxyCollection`, `ProxySettings`.
  - `system.rs` — performance policy, runtime resolution mode, translator config, text processing, logging, admin/system integration, shortcuts, IPC, `BootstrapConfig`, `AppPaths`.
- `profile.rs` + `profile/`:
  - `asr.rs` — `AsrBackendTab`, `VoicePreprocessingPreset`, `VoicePreprocessingConfig`, `AsrEngineProfile`.
  - `translator.rs` — `TranslatorTab`, `TranslatorProfile`.
  - `tts.rs` — `TtsBackendTab`, `TtsProfile`.
- `lang_cache.rs` + `lang_cache/asr.rs` — language catalogs, overrides, and dynamic cache.
- `backup.rs`, `custom_tasks.rs`, `db.rs`, `filter.rs`, `model_spec.rs`, `subtitle.rs`, `transcript.rs`.

### `crates/st-models/src/`
- `runtimes.rs` + `runtimes/`:
  - `types.rs` — `RuntimePackId`, `RuntimeMarker`, `RuntimePackState`, `RuntimePackInfo`, install progress/events, GitHub release structs.
  - `inspect.rs` — `pack_dir`, marker I/O, binary detection, `inspect_runtime_packs*`, `verify_runtime_pack`, `find_managed_*`.
  - `assets.rs` — release asset platform matching, GitHub scraping/version selection, archive URL validation.
  - `install.rs` — safe archive extraction (`zip` / `tar`), progress tracking, import, install, uninstall.
  - `tests.rs` — runtime archive, extraction cancellation, and inspection unit tests.
- `catalog.rs`, `checkpoints.rs`, `custom.rs`, `downloader.rs`, `kyutai.rs`, `listing.rs`, `registry.rs`, `rust_asr.rs`, `sherpa.rs`, `speech_build.rs`, `telemetry.rs`, `workers.rs`.

### ONNX speech recognition

- st-asr/src/onnx.rs resolves the provider, model graphs and validated arguments for live and batch transcription. Its worker module keeps one recognizer across segments, keyed by runtime, model files, modification times and options. Cancellation discards any unconsumed response. The ASR idle timeout releases the child process.
- st-worker/src/sherpa.rs loads the selected ONNX Runtime and Sherpa C library in that child. Each utterance gets a new stream. The C structure layout in sherpa/config.rs is specific to Sherpa 2.0.4. Check the installed C header before extending the version guard. Unsupported layouts, CLI-only packs and providers requiring special configuration use the original file decoder.

### Optional speech processing

- Each ASR profile stores independent opt-ins in `AsrHelpers`. `pages/settings/speech_asr/helper_controls.rs` owns [setup and selection](SPEECH_HELPERS.md). A helper never replaces the profile’s transcription model.
- `st-models/src/onnx_env.rs` keeps the shared dynamic ONNX environment alive for ASR and TTS. `st-asr/src/helpers.rs` resolves registry paths and owns CPU sessions for one recording or batch file. Session and model failures fall back independently.
- `st-audio/src/vad.rs` accepts a per-stream scoring function. The audio worker calls it on 512-sample frames outside the device callback. `helpers/silero.rs` retains recurrent state and preceding context for each stream.
- `helpers/turns.rs` converts local Pyannote predictions into turn boundaries before transcription. `diarization.rs` assigns recording-level labels. `helpers/alignment.rs` runs CTC Viterbi alignment after recognition. English Wav2Vec2 takes priority over multilingual MMS when both are enabled. `helpers/alignment/text.rs` uses ICU word boundaries for unspaced scripts and Uroman for MMS input, retaining original transcript spans. The live path processes final utterances only. The batch path shares the same code.

### `crates/st-translate/src/`
- `web_free.rs` + `web_free/`:
  - `providers.rs` — catalog of 39 free web providers and display name lookup.
  - `backends.rs` — provider-specific HTTP implementations (Google, Bing/Edge, DeepL RPC, Yandex, MyMemory, Lingva, etc.).
  - `languages.rs` — dynamic upstream language list fetching with fallback.

### `crates/st-tts/src/`

- `phonemizer.rs` selects eSpeak NG or the built-in rules in `phonemizer/{scripts,european}.rs`. The UI supplies the executable from its runtime scan or a profile override. Subprocess execution belongs on the synthesis worker thread.
- `kokoro.rs` matches voices, resolves style embeddings and applies the model vocabulary. `piper.rs` reads voice metadata and inference scales. `piper/tokens.rs` handles Unicode decomposition, clusters and token padding. Both engines use `onnx_runtime.rs`.
- `pocket.rs` runs the Pocket CLI independently of the ONNX phonemizer. `st-audio/src/playback.rs` resamples speech clips for the output device.
- The UI constructs engines in `pages/s2s.rs`. Profile controls live in `pages/settings_more/tts_studio/`. When adding a synthesis option, update the preview signature in `translator_tester.rs` so Play regenerates audio after the option changes.

### `crates/st-ui/src/`

- app_view/profile_edits.rs subscribes to user edits for speech, translation and voice profiles. Apply the changed field immediately to the selected ID and mark the state dirty for a debounced write. Loading another profile uses set_value, which does not emit a user edit.

**Design system & shared infrastructure (delegated to `gpui-fluent-widgets`)**
- `fluent.rs` + `fluent/`:
  - `theme.rs` — re-exports `FluentTheme`, `ThemeColor`, `interface_font`, `sync_interface_font`, `parse_hex_color` from `gpui-fluent-widgets`, plus `to_fw_theme_mode` / `theme_from_mode` adapters for `st_core::ThemeMode`.
  - `tooltip.rs`, `scrollbar.rs`, `slider.rs`, `flags.rs`, `meters.rs`, `setup_flow.rs` — thin re-exports of `gpui-fluent-widgets`.
  - `controls.rs` — re-exports `fluent_icon`, `group_box`, `setting_card`, `fluent_btn`, `guarded_*`, `fluent_checkbox`, `badge`, `section_label`, `fluent_divider`, `settings_page_header` from `gpui-fluent-widgets`, keeping only app-specific wrappers (`combo_trigger*` wired to `trigger_bounds_tracker()`, `floating_dropdown`, `searchable_floating_dropdown`, `fluent_switch`, `pivot_tab`, `stepper_step`, `fluent_download_progress_card`, `fluent_pagination_bar`, `word_limit`).
- `text_input.rs` — re-exports `FluentTextInput`, `TextInputEvent` from `gpui-fluent-widgets`.
- `columns.rs` — re-exports `ColumnOwner`, `Columns`, `Table` and implements `ColumnOwner for SpeechTranslateApp`.
- `anim.rs` — re-exports `Tween` and wraps `gpui_fluent_widgets::UiAnimator` with `st_core::AnimationConfig` adapters.
- `icons.rs` — composite `FluentAssets` serving `app/icon.png` and delegating all `icons/*.svg` assets to `gpui_fluent_widgets::FluentAssets`.
- `dropdown_window.rs`, `platform.rs` (+ `platform/{dictation,closing_input}.rs`) — host OS popup window & native platform integration.

**Application state (`AppState`)**
- `state.rs` + `state/`:
  - `types.rs` — navigation enums, dropdown IDs, notices, media hub filters/sorts, batch/history/log/updater DTOs, `UiEvent`, `PendingConfirm`.
  - `editor.rs` — `EditorSource`, `EditorState`, undo/redo, playback tick.
  - `languages.rs` — source/target language lookup, swap, display labels, cache save.
  - `audio.rs` — device dropdowns, preferred devices, live preprocessing sync, serialized `change_audio_device`.
  - `readiness.rs` — runtime & profile readiness checks, `capture_guards`, translator resolution.
  - `persistence.rs` — logging, notices, confirm prompts, SQLite/JSON save & dirty flush, `{base_dir}` relocation, hardware & runtime refresh.
  - `history.rs` — session grouping, speaker rename/reset, live subtitle clear/partials.
  - `projects.rs` — Media Hub projects, batch result saving, editor open/freshness/audio attach/snapshot save, TTS config sync.

**Root shell (`SpeechTranslateApp`)**
- `app_view.rs` + `app_view/`:
  - `startup.rs` — `new_with_services` (text inputs, event subscriptions, background workers).
  - `navigation.rs` — page & Settings section navigation, dropdown toggles, sidebar collapse, nav rail item helper.
  - `profiles.rs` — loading/saving proxy/ASR/translator/TTS inputs, custom model metadata fetch, cloud ASR test, `build_translator_config_from_profile`.
  - `capture.rs` — custom task execution, hotkey handling, audio monitor, recording/pause toggle.
  - `live_pipeline.rs` — `enqueue_speech`, `pending_speech`, `process_live_partial`, `process_live_segment`.
  - `ipc_handler.rs` — `handle_ipc_command`.
  - `shell.rs` — `impl Render for SpeechTranslateApp` (top bar, rail, banners, modals, dialogs).

**Secondary & modal windows**
- `overlay.rs` + `overlay/{subtitle,toolbar,context_menu}.rs` — floating subtitle windows, detached toolbar, right-click menu.
- `editor_window.rs` + `editor_window/`:
  - `confirm.rs`, `style.rs`, `timecode.rs`, `tracks.rs`, `video.rs`
  - `timeline.rs` — snapping, hit-testing, ruler labels, zoom, drag handling, timeline bar.
  - `transport.rs` — playback commands, follow playhead, transport & trim controls.
  - `studio.rs` + `studio/{home,panels,delivery,edits,tests}.rs` — Editor Hub home, split workspace panels/menus, delivery export queue, segment edit actions.
- `task_editor_window.rs` + `task_editor_window/{hotkey_editor,custom_tasks_manager,custom_task_editor,toolbar_item_editor}.rs`.
- `general_modals.rs` + `general_modals/{changelog,onboarding}.rs` + `general_modals/onboarding/step_engine.rs`.
- `history_window.rs`, `quick_control_window.rs`, `repo_activity_window.rs`, `capture_review.rs`, `dictation.rs`, `model_languages.rs`, `updater.rs`.

**Pages (`crates/st-ui/src/pages/`)**
- `live.rs` + `live/{drawer,meter}.rs` — Transcribe workspace, collapsible Live Features drawer, bottom dB meter.
- `batch.rs` + `batch/{hub,queue,review,import_queue,thumbnails,tests}.rs` — Media Hub, Batch queue, import review modal, thumbnails.
- `runtimes_ui.rs` + `runtimes_ui/{directory,packs,actions,kyutai,tests}.rs` — runtime directory card, expandable runtime pack cards, install/import/version actions, Kyutai card.
- `settings.rs` + `settings/`:
  - `general.rs` (`General`, `Startup`, `Appearance`)
  - `transcription.rs` (`Transcription`, `Audio & VAD`)
  - `speech_asr.rs` + `speech_asr/{header,actions,helper_controls,model_use,preprocessing}.rs` (`STT / ASR` tabs, profiles, models, languages, preprocessing, diarization)
  - `translation.rs` + `translation/{web_tab,nmt_tab,api_tab}.rs` (`Translation` tabs, DeepL quota, NMT, web pool)
  - `hotkeys.rs`, `overlays.rs`, `ipc.rs`, `storage.rs`, `diagnostics.rs`
- `settings_more.rs` + `settings_more/`:
  - `sound.rs`, `key_overrides.rs`, `proxy.rs`, `custom_model_modal.rs`, `translator_tester.rs`
  - `tts_studio.rs` + `tts_studio/{preview,pocket,engines}.rs`
- `settings_extra.rs` + `settings_extra/{animations,performance,hallucination_filters,overlay_toolbar}.rs`.
- `recommendations.rs` and `recommendations/ranking.rs` share the hardware and language checks between the live and batch dialog and the model table. `settings.rs` keeps the ASR header above its scroll container. The header uses the same ready profiles as Live and Batch.
- Opening the model guide starts a background load check in `st-models/src/telemetry.rs`. The guide keeps the minimum available memory and peak usage for 60 seconds. The status bar continues to show its own current snapshot. The guide uses the primary detected GPU, or shared memory for Apple Silicon.
- `state/recommendations.rs` holds a rolling window of up to 12 finalized local ASR timings in memory. It skips clips under 500 ms and the first qualifying inference, and resets when the model, accelerator or language changes or after five idle minutes. The live policy flags slow recognition after five samples if the 75th percentile exceeds 0.65 seconds per second of audio or 1.2 seconds per phrase. These are responsiveness targets. They do not measure transcription accuracy or end-to-end caption latency.
- `about.rs`, `backup_ui.rs`, `history.rs`, `lang_override_ui.rs`, `log.rs`, `s2s.rs`, `tools.rs`, `settings_search.rs`.

---

## 4. Conventions & Rules for Future Changes

1. **Keep files focused and readable:** Target roughly **200–800 lines** per module. When a file grows past **~1,000–1,200 lines**, or a single render/logic function grows past **~400–500 lines**, split it by semantic feature (tab, card, step, or domain action) — never by syntax type (`structs.rs` / `impls.rs`).
2. **Use `foo.rs` + `foo/` facades (no `mod.rs`):** Keep the parent file thin with `mod` declarations and `pub use` / `pub(crate) use` re-exports so external import paths stay stable and flat.
3. **Prefer borrowed `*Ctx<'a>` structs over giant tuples or wide parameter lists:** When extracting a section renderer out of a page, group its inputs into a cohesive private `struct FooCtx<'a>`.
4. **Colocate async/side-effect helpers in `actions.rs` (or `impl AppState` / `impl SpeechTranslateApp` domain modules):** Keep pure UI layout code separate from network/file/process orchestration.
5. **Narrow visibility (`pub(super)` / `pub(in crate::...)` / `pub(crate)`):** Do not make internal helpers `pub` unless external crates or tests genuinely need them.
6. **Follow relative asset paths carefully:** When moving a file deeper by one folder, adjust any `include_str!` / `include_bytes!` relative path (e.g., `../../../assets/...` -> `../../../../assets/...`).

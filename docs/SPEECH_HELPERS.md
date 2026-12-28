# Optional speech helpers

Start with built-in processing. If speech is already segmented well and you only need the transcript, you can leave all three helpers off. Each helper adds CPU work and memory use. You can enable them independently.

## Which helper should I try?

| What you hear or see | Built-in behavior | Optional model and tradeoff |
| --- | --- | --- |
| Keyboard noise or fans trigger transcription | Voice detection uses signal level relative to the configured gate. | **Silero VAD** detects speech patterns in 32 ms frames. It can reject loud background sounds. Check quiet speech after turning it on and lower the VAD threshold if needed. |
| You need individual English words timed for subtitle editing | The app keeps the timings returned by your recognizer, which may cover only a whole phrase. | **Wav2Vec2** aligns recognized English words with the original audio. It can fill in missing timing or refine rough timing. It adds a second inference pass and does not correct the transcript. |
| Two people take turns within one continuous chunk | Speaker diarization assigns one speaker per chunk using an acoustic signature. | **Pyannote** looks for sustained speaker changes before transcription. It can split a rapid exchange into separate turns. Splitting can also reduce transcription context, and speaker labels can still be wrong. |

## Setup

1. Open **Settings → STT / ASR** and select or add a profile under **whisper.cpp** or **Sherpa ONNX**.
2. Find **Optional speech helpers** below the profile defaults. If prompted, choose **Install runtime** to get ONNX Runtime. A GPU is unnecessary.
3. Choose **Get** for a model. The status bar’s **Setup log** shows download progress. Files already installed through **Models & Weights** are reused.
4. Turn on the helper. This also enables its corresponding profile option. Turning the helper off keeps the option available with built-in processing. You can remove the files through **Models & Weights → Installed**.
5. Start a new recording or batch job. Live controls and batch options can temporarily disable the corresponding stage. If a helper fails to load, the app logs a warning and uses built-in processing for that stage.

## Limits

- The helpers run locally on the CPU. A cloud translator, if enabled separately, still uses its configured service.
- Wav2Vec2 needs English source audio and an English transcript. Select English explicitly if automatic language detection returns no language. It skips direct speech translation, cues with unsupported characters such as digits, weak matches and cues outside 0.1–30 seconds. Existing timings are preserved for skipped cues. Word timings are stored with the transcript. Subtitle cue boundaries stay unchanged.
- Pyannote detects turns within each audio window. The existing acoustic matcher links speaker labels across windows. It cannot isolate simultaneous voices or identify people by name. The profile’s speaker limit still applies.
- Live previews can change when the final utterance is split or aligned. Use the finalized transcript to compare results on the same recording.

## Model references

[Silero VAD](https://github.com/snakers4/silero-vad) · [English Wav2Vec2 ONNX](https://huggingface.co/onnx-community/wav2vec2-base-960h-ONNX) · [Pyannote segmentation](https://huggingface.co/pyannote/segmentation-3.0) · [Pyannote ONNX export](https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0)

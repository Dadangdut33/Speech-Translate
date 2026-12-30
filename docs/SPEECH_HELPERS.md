# Optional speech helpers

Start with built-in processing. If speech is already segmented well and you only need the transcript, you can leave all helpers off. Each helper adds CPU work and memory use. You can enable them independently.

## Which helper should I try?

| What you hear or see | Built-in behavior | Optional model and tradeoff |
| --- | --- | --- |
| Keyboard noise or fans trigger transcription | Voice detection uses signal level relative to the configured gate. | **Silero VAD** detects speech patterns in 32 ms frames. It can reject loud background sounds. Check quiet speech after turning it on and lower the VAD threshold if needed. |
| You need individual English words timed for subtitle editing | The app keeps the timings returned by your recognizer, which may cover only a whole phrase. | **Wav2Vec2** aligns recognized English words with the original audio. It can fill in missing timing or refine rough timing. It adds a second inference pass and does not correct the transcript. |
| You need word timing in another language | The app keeps whatever word timings the recognizer provides. | **MMS multilingual alignment** matches source speech to recognized words in many languages. It adds a second pass and a roughly 318 MB download. Its [model license](https://huggingface.co/onnx-community/mms-300m-1130-forced-aligner-ONNX) is CC BY-NC 4.0 for noncommercial use. |
| Two people take turns within one continuous chunk | Speaker diarization assigns one speaker per chunk using an acoustic signature. | **Pyannote** looks for sustained speaker changes before transcription. It can split a rapid exchange into separate turns. Splitting can also reduce transcription context, and speaker labels can still be wrong. |

## Setup

1. Open **Settings → STT / ASR** and select or add a profile under **whisper.cpp** or **ONNX**.
2. Find **Optional speech helpers** below the profile defaults. If prompted, choose **Install runtime** to get ONNX Runtime. A GPU is unnecessary.
3. Choose **Get** for a model. The status bar’s **Setup log** shows download progress. Files already installed through **Models & Weights** are reused.
4. Turn on the helper. This also enables its corresponding profile option. Turning the helper off keeps the option available with built-in processing. You can remove the files through **Models & Weights → Installed**.
5. Start a new recording or batch job. Live controls and batch options can temporarily disable the corresponding stage. If a helper fails to load, the app logs a warning and uses built-in processing for that stage.

## How word alignment chooses a language

Enable **MMS · Multilingual** once for each profile that needs it. The app uses the recognizer’s detected language when available, followed by your selected source language. MMS can also align text when the source language is unknown. No separate model download is needed for each language. Click **View 129 languages** under **MMS · Multilingual** in **Optional speech helpers** to search by name or code before downloading. The same list is available from the **Multilingual** cell in **Models & Weights**. The bundled list contains 129 distinct codes from the [ONNX model card](https://huggingface.co/onnx-community/mms-300m-1130-forced-aligner-ONNX). The publisher repeats some codes. The count can change with a metadata refresh or manual override. The recognizer still needs to support the spoken language.

If you also enable **Wav2Vec2 · English**, it gets the first attempt on English. MMS handles other languages and can retry an English cue when Wav2Vec2 cannot align it. The two helpers use more memory together. For English alone, start with Wav2Vec2.

Both helpers align the source transcript before text translation. They skip direct speech translation, cues with unsupported characters such as digits, weak matches and cues outside 0.1–30 seconds. The app keeps any existing word timings on skipped cues. It never moves the subtitle cue boundaries.

## Limits

- The helpers run locally on the CPU. A cloud translator, if enabled separately, still uses its configured service.
- MMS uses a romanized copy of the text and keeps the original script in the transcript. Pronunciation and word boundaries can be ambiguous, especially in scripts without spaces. A timing may cover a character or a group of words. Check the result against the audio before exporting.
- Pyannote detects turns within each audio window. The existing acoustic matcher links speaker labels across windows. It cannot isolate simultaneous voices or identify people by name. The profile’s speaker limit still applies.
- Live previews can change when the final utterance is split or aligned. Use the finalized transcript to compare results on the same recording.

## Model references

[Silero VAD](https://github.com/snakers4/silero-vad) · [English Wav2Vec2 ONNX](https://huggingface.co/onnx-community/wav2vec2-base-960h-ONNX) · [Pyannote segmentation](https://huggingface.co/pyannote/segmentation-3.0) · [Pyannote ONNX export](https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0)

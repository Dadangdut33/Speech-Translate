# ASR profile options

Open **Settings → STT / ASR**, select an engine and profile, then choose **Supported options**. Enter options on one line and click **Save Profile**. Restart an active capture or start a new batch to use the saved settings consistently.

Use `--name value` or `--name=value`. Quote text that contains spaces. An option takes precedence over the matching profile control. Clear the field and save to return to the profile controls and runtime defaults.

## Examples

| Engine and model | Example | What it changes |
| --- | --- | --- |
| whisper.cpp | `--prompt "GPUI, Rust, SQLite" --beam-size 2` | Suggests spellings and narrows the search. A smaller beam can reduce latency at the cost of accuracy. |
| whisper.cpp | `--max-len 50 --split-on-word` | Asks the decoder to split long segments at word boundaries. The subtitle window has separate line wrapping controls. |
| Sherpa ONNX, Zipformer | `--decoding-method=modified_beam_search --max-active-paths=4` | Keeps multiple hypotheses during decoding. This can take more CPU time. |
| Sherpa ONNX, Parakeet TDT | `--blank-penalty=0.1` | May reduce missed words, with a risk of extra words. TDT requires greedy decoding. |
| Sherpa ONNX, Canary | `--canary-use-pnc=false` | Disables automatic punctuation and capitalization. |
| Sherpa ONNX, SenseVoice | `--sense-voice-use-itn=true` | Enables inverse text normalization, such as converting spoken numbers to digits. |
| All Sherpa ONNX models, including Moonshine, NeMo CTC and Paraformer | `--num-threads=3` | Sets the number of inference threads. |
| Trit | `--precision f16 --beam 2` | Requests half precision and a two-candidate beam. Beam tuning applies to Whisper, Moonshine and Canary. GGUF models keep their stored weight types. |
| Qwen3-ASR CLI | `-t 4 -S 30 -W 2 --past-text yes` | Uses four threads and looks for quiet cuts around 30 seconds, reusing text within the same input. The app may supply shorter chunks. |
| Cloud, OpenAI-compatible | `--prompt "GPUI, Rust" --temperature 0.2` | Sends prompt and temperature as request fields. A provider can reject unsupported fields. Testing the connection checks the endpoint only. |

## How options reach the engine

- **whisper.cpp** uses a persistent server when available. Thread count, processor count and flash attention affect startup. Changing them reloads the server on next use. Other decoding options travel with each request. The one-shot CLI receives equivalent arguments. The optional embedded build uses the options supported by its Rust bindings.
- **Sherpa ONNX** limits flags by model family. Check the options after switching models. An incompatible profile needs to be edited and saved before it becomes ready again.
- **Trit** also accepts `--no-cache` to disable reading and writing mapped weight caches. This can increase load time.
- **Qwen3-ASR** also accepts a quoted prompt, `--skip-silence` and `--enc-window-sec`. Qwen weights loaded in Trit use Trit options.
- **Kyutai** uses the [bundled worker](../runtimes/kyutai/src/main.rs). Its model directory and compute device come from the profile. It has no additional decoding flags.
- **Cloud** options go to the selected provider. Prompts are stored with the profile, and local CLI arguments may be visible in process listings. Keep credentials out of this field.

The app validates option names and values when you save and before inference. It passes arguments directly without launching a shell. Model and audio paths, output files and formats, network addresses, device selection, and language routing stay under app control. If an older runtime rejects an option, clear the field or update that runtime.

## Runtime references

- [whisper.cpp server request handling](https://github.com/ggml-org/whisper.cpp/blob/master/examples/server/server.cpp), [whisper-cli](https://github.com/ggml-org/whisper.cpp/blob/master/examples/cli/cli.cpp) and [whisper-rs decoder settings](https://docs.rs/whisper-rs/0.16.0/whisper_rs/struct.FullParams.html)
- [Sherpa offline recognizer](https://github.com/k2-fsa/sherpa-onnx/blob/master/sherpa-onnx/csrc/offline-recognizer.cc) and [transducer decoder constraints](https://github.com/k2-fsa/sherpa-onnx/blob/master/sherpa-onnx/csrc/offline-recognizer-transducer-impl.h)
- [Trit transcription reference](https://github.com/Hi9841/trit/blob/v0.30.0/docs/reference.md) and [Qwen ASR CLI 0.10.4](https://docs.rs/crate/qwen-asr-cli/0.10.4/source/src/main.rs)
- [Kyutai Rust reference](https://github.com/kyutai-labs/delayed-streams-modeling/blob/main/stt-rs/src/main.rs) and [OpenAI audio transcription API](https://platform.openai.com/docs/api-reference/audio/createTranscription)

# Local speech runtimes

1. In **Settings → STT / ASR**, select the speech engine. Choose **Auto** or **App only** for managed runtimes.
2. **Install** downloads a compatible upstream release. **Latest** is the default. Use the version selector to pin a different release for this session. **Build** compiles whisper.cpp from pinned source with CMake, Git and a native compiler.
3. **Import** accepts a trusted HTTPS archive link (ZIP, TGZ or TAR.GZ). You can also browse for a local runtime. Imported executables run with your account permissions. Verify the publisher before importing.
4. Select **Get** to download weights and **Use** to select a model. **Add custom model** associates files with a compatible architecture on the current engine tab. For multi-file checkpoints, select the folder containing the weights, configuration and tokenizer.


### Speech recognition

Install [Trit](https://github.com/Hi9841/trit/releases) for Windows x64, Linux x64 or ARM64, or Apple Silicon. The Trit tab includes Qwen3-ASR 0.6B and quantized 0.6B and 1.7B checkpoints. Linux x64 and Apple Silicon also have a separate CPU-only [Qwen ASR CLI](https://github.com/huanglizhuo/QwenASR/releases) tab.

Trit's official builds include [GPU support](https://github.com/Hi9841/trit/blob/v0.29.0/docs/reference.md#gpu). Select GPU in your profile. Trit chooses the graphics backend. Short clips and some model operations can still run on CPU. For a manual build, keep the default Cargo features enabled.

Speech Translate runs these tools as child processes with temporary mono 16 kHz WAV files. Each call loads model weights. If live previews fall behind, use a smaller model, increase the preview interval or request completed segments only.

**System** searches PATH and **Auto** checks the app folder first. Rescan after installing a tool manually. Import copies the executable to `<runtimes>/rust-asr/<name>/`. Keep supporting libraries beside it. Model downloads go to the configured Models folder.

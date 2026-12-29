//! C layout from sherpa-onnx 2.0.4, sherpa-onnx/c-api/c-api.h.
//! Keep the version check in serve() in sync with this layout. Single pointer
//! sub-configurations are represented by their only field. Arrays are used
//! for consecutive pointer fields with the same alignment.
use std::ffi::{CString, c_char};
type Str = *const c_char;

#[repr(C)]
#[derive(Default)]
struct Whisper {
    paths_and_language: [Str; 4],
    tail: i32,
    token_times: i32,
    segment_times: i32,
}

#[repr(C)]
#[derive(Default)]
struct SenseVoice {
    model: Str,
    language: Str,
    itn: i32,
}

#[repr(C)]
#[derive(Default)]
struct Canary {
    encoder: Str,
    decoder: Str,
    source: Str,
    target: Str,
    pnc: i32,
}

#[repr(C)]
#[derive(Default)]
struct Nano {
    strings: [Str; 6],
    max_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    language: Str,
    itn: i32,
    hotwords: Str,
}
#[repr(C)]
#[derive(Default)]
struct Qwen {
    models: [Str; 4],
    max_len: i32,
    max_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    hotwords: Str,
}
#[repr(C)]
#[derive(Default)]
struct Cohere {
    paths_and_language: [Str; 3],
    punctuation: i32,
    itn: i32,
}

#[repr(C)]
#[derive(Default)]
struct Models {
    encoder: Str,
    decoder: Str,
    joiner: Str,
    paraformer: Str,
    nemo_ctc: Str,
    whisper: Whisper,
    tdnn: Str,
    tokens: Str,
    threads: i32,
    debug: i32,
    provider: Str,
    model_type: Str,
    modeling_unit: Str,
    bpe_vocab: Str,
    telespeech: Str,
    sense: SenseVoice,
    moonshine: [Str; 5],
    fire_red: [Str; 2],
    dolphin: Str,
    zipformer_ctc: Str,
    canary: Canary,
    wenet: Str,
    omnilingual: Str,
    medasr: Str,
    nano: Nano,
    fire_red_ctc: Str,
    qwen: Qwen,
    cohere: Cohere,
    w2v_bert: Str,
    kaldi: Str,
}

#[repr(C)]
#[derive(Default)]
struct LanguageModel {
    model: Str,
    scale: f32,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct Config {
    rate: i32,
    features: i32,
    models: Models,
    lm: LanguageModel,
    method: Str,
    paths: i32,
    hotwords: Str,
    score: f32,
    rules: Str,
    archives: Str,
    blank: f32,
    homophones: [Str; 3],
    ctc_graph: Str,
    ctc_max: i32,
}

impl Config {
    // Strings live in the caller's pool through recognizer destruction.
    pub(super) fn build(args: &[String], pool: &mut Vec<CString>) -> Result<Self, &'static str> {
        let mut cfg = Self {
            rate: 16000,
            features: 80,
            method: c"greedy_search".as_ptr(),
            paths: 4,
            ..Default::default()
        };
        let model = &mut cfg.models;
        model.threads = 2;
        model.canary.pnc = 1;
        for arg in args {
            let (name, value) = arg.split_once('=').ok_or("Malformed option")?;
            let string = CString::new(value).map_err(|_| "Invalid option")?;
            let ptr = string.as_ptr();
            pool.push(string);
            match name {
                "--provider" => model.provider = ptr,
                "--tokens" => model.tokens = ptr,
                "--encoder" => model.encoder = ptr,
                "--decoder" => model.decoder = ptr,
                "--joiner" => model.joiner = ptr,
                "--model-type" => model.model_type = ptr,
                "--paraformer" => model.paraformer = ptr,
                "--nemo-ctc-model" => model.nemo_ctc = ptr,
                "--canary-encoder" => model.canary.encoder = ptr,
                "--canary-decoder" => model.canary.decoder = ptr,
                "--canary-src-lang" => model.canary.source = ptr,
                "--canary-tgt-lang" => model.canary.target = ptr,
                "--canary-use-pnc" => model.canary.pnc = i32::from(value == "true"),
                "--sense-voice-model" => model.sense.model = ptr,
                "--sense-voice-language" => model.sense.language = ptr,
                "--sense-voice-use-itn" => model.sense.itn = i32::from(value == "true"),
                "--moonshine-preprocessor" => model.moonshine[0] = ptr,
                "--moonshine-encoder" => model.moonshine[1] = ptr,
                "--moonshine-uncached-decoder" => model.moonshine[2] = ptr,
                "--moonshine-cached-decoder" => model.moonshine[3] = ptr,
                "--num-threads" => {
                    model.threads = value.parse().map_err(|_| "Invalid thread count")?
                }
                "--decoding-method" => cfg.method = ptr,
                "--max-active-paths" => {
                    cfg.paths = value.parse().map_err(|_| "Invalid path count")?
                }
                "--blank-penalty" => {
                    cfg.blank = value.parse().map_err(|_| "Invalid blank penalty")?
                }
                _ => return Err("Unsupported decoder option"),
            }
        }
        if model.tokens.is_null() || model.provider.is_null() {
            return Err("Missing recognizer options");
        }
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::Config;
    #[test]
    fn model_options_survive_translation_to_native_config() {
        let mut strings = vec![];
        let defaults = Config::build(
            &["--provider=cpu".into(), "--tokens=tokens.txt".into()],
            &mut strings,
        )
        .unwrap();
        assert_eq!(
            (defaults.models.sense.itn, defaults.models.canary.pnc),
            (0, 1)
        );
        let args = [
            "--provider=cuda",
            "--tokens=tokens.txt",
            "--num-threads=3",
            "--decoding-method=modified_beam_search",
            "--max-active-paths=12",
            "--blank-penalty=0.4",
            "--canary-use-pnc=false",
            "--sense-voice-use-itn=false",
        ]
        .map(String::from);
        let config = Config::build(&args, &mut strings).unwrap();
        assert_eq!(config.models.threads, 3);
        assert_eq!(config.paths, 12);
        assert_eq!(config.blank, 0.4);
        assert_eq!(config.models.canary.pnc, 0);
        assert_eq!(config.models.sense.itn, 0);
        assert!(Config::build(&["--unsupported=x".into()], &mut strings).is_err());
    }
}

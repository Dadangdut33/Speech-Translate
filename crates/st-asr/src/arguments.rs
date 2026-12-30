//! Profile arguments are data, never shell commands. Validate imported profiles
//! again at the point of execution. Keep UI help and accepted options in sync.
use crate::AsrError;
use st_core::{AsrBackendTab as Tab, ModelInferenceParams, ModelRuntime};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
enum Value {
    Switch,
    Prompt,
    Integer(i32, i32),
    Number(f32, f32),
    Choice(&'static [&'static str]),
}
use Value::*;

impl Value {
    fn accepts(self, value: &str) -> bool {
        match self {
            Switch => false,
            Prompt => !value.trim().is_empty() && !value.starts_with('-'),
            Integer(min, max) => value.parse::<i32>().is_ok_and(|x| (min..=max).contains(&x)),
            Number(min, max) => value.parse::<f32>().is_ok_and(|x| (min..=max).contains(&x)),
            Choice(choices) => choices.contains(&value),
        }
    }

    fn hint(self) -> String {
        match self {
            Switch => String::new(),
            Prompt => " \"text\"".into(),
            Integer(min, max) => format!(" {min}..{max}"),
            Number(min, max) => format!(" {min}..{max}"),
            Choice(choices) => format!(" {}", choices.join("|")),
        }
    }
}

type OptionSpec = (&'static str, Value);
const COMMON: &[OptionSpec] = &[("--prompt", Prompt), ("--temperature", Number(0., 1.))];
const WHISPER: &[OptionSpec] = &[
    ("--threads", Integer(1, 256)),
    ("--beam-size", Integer(1, 8)),
    ("--best-of", Integer(1, 8)),
    ("--no-speech-thold", Number(0., 1.)),
    ("--max-context", Integer(-1, 448)),
    ("--max-len", Integer(0, 65535)),
    ("--split-on-word", Switch),
    ("--audio-ctx", Integer(0, 1500)),
    ("--word-thold", Number(0., 1.)),
    ("--entropy-thold", Number(0., 100.)),
    ("--logprob-thold", Number(-100., 0.)),
    ("--temperature-inc", Number(0., 1.)),
    ("--no-fallback", Switch),
    ("--suppress-nst", Switch),
    ("--flash-attn", Switch),
    ("--no-flash-attn", Switch),
];
const EXTERNAL: &[OptionSpec] = &[
    ("--processors", Integer(1, 16)),
    ("--carry-initial-prompt", Switch),
];
const TRANSDUCER: &[OptionSpec] = &[
    (
        "--decoding-method",
        Choice(&["greedy_search", "modified_beam_search"]),
    ),
    ("--max-active-paths", Integer(1, 64)),
    ("--blank-penalty", Number(0., 100.)),
];

fn options(tab: Tab, runtime: Option<&ModelRuntime>) -> Vec<OptionSpec> {
    match tab {
        Tab::WhisperCpp => {
            let mut opts = COMMON.to_vec();
            opts.extend_from_slice(WHISPER);
            if !crate::WHISPER_CPP_ENABLED {
                opts.extend_from_slice(EXTERNAL);
            }
            opts
        }
        Tab::OnnxLocal => {
            let mut opts = vec![("--num-threads", Integer(1, 256))];
            match runtime {
                // Sherpa's stateless TDT decoder rejects modified beam search.
                Some(ModelRuntime::OnnxParakeet) => {
                    opts.push(("--decoding-method", Choice(&["greedy_search"])));
                    opts.push(("--blank-penalty", Number(0., 100.)));
                }
                Some(ModelRuntime::OnnxZipformer) => opts.extend_from_slice(TRANSDUCER),
                Some(ModelRuntime::OnnxCanary) => {
                    opts.push(("--canary-use-pnc", Choice(&["true", "false"])))
                }
                Some(ModelRuntime::OnnxSenseVoice) => {
                    opts.push(("--sense-voice-use-itn", Choice(&["true", "false"])))
                }
                _ => {}
            }
            opts
        }
        Tab::Trit => vec![
            (
                "--precision",
                Choice(&["auto", "int8", "f16", "f32", "q8_0"]),
            ),
            ("--beam", Integer(1, 16)),
            ("--no-cache", Switch),
        ],
        Tab::Qwen => vec![
            ("-t", Integer(1, 256)),
            ("-S", Number(0., 3600.)),
            ("-W", Number(0., 60.)),
            ("--prompt", Prompt),
            ("--skip-silence", Switch),
            ("--enc-window-sec", Number(1., 8.)),
            ("--past-text", Choice(&["yes", "no", "auto"])),
        ],
        Tab::CloudOpenAi => COMMON.to_vec(),
        Tab::Kyutai => vec![],
    }
}

pub fn supported(tab: Tab, runtime: Option<&ModelRuntime>) -> String {
    options(tab, runtime)
        .iter()
        .map(|(name, kind)| format!("{name}{}", kind.hint()))
        .collect::<Vec<_>>()
        .join("   ")
}

fn canonical(tab: Tab, name: &str) -> &str {
    if tab != Tab::WhisperCpp {
        return name;
    }
    match name {
        "-t" => "--threads",
        "-p" => "--processors",
        "-bs" => "--beam-size",
        "-bo" => "--best-of",
        "-tp" => "--temperature",
        "-tpi" => "--temperature-inc",
        "-nth" => "--no-speech-thold",
        "-mc" => "--max-context",
        "-ml" => "--max-len",
        "-sow" => "--split-on-word",
        "-ac" => "--audio-ctx",
        "-wt" => "--word-thold",
        "-et" => "--entropy-thold",
        "-lpt" => "--logprob-thold",
        "-nf" => "--no-fallback",
        "-sns" => "--suppress-nst",
        "-fa" => "--flash-attn",
        "-nfa" => "--no-flash-attn",
        _ => name,
    }
}

type Values = BTreeMap<&'static str, String>;

pub fn validate(tab: Tab, runtime: Option<&ModelRuntime>, raw: &str) -> Result<(), String> {
    parse(tab, runtime, raw).map(|_| ())
}

fn parse(tab: Tab, runtime: Option<&ModelRuntime>, raw: &str) -> Result<Values, String> {
    let mut values = Values::new();
    if raw.is_empty() {
        return Ok(values);
    }
    if raw.len() > 4096 || raw.contains(['\r', '\n', '\0']) {
        return Err("Use a single line of up to 4096 bytes.".into());
    }
    let opts = options(tab, runtime);
    let mut words = shlex::split(raw)
        .ok_or("Check for an unclosed quote or trailing backslash.")?
        .into_iter();
    while let Some(token) = words.next() {
        let (key, inline) = token
            .split_once('=')
            .map_or((token.as_str(), None), |(a, b)| (a, Some(b)));
        let Some(&(name, kind)) = opts.iter().find(|(name, _)| *name == canonical(tab, key)) else {
            // Never echo arbitrary positional text, credentials or prompt contents in notices.
            let label = if key.starts_with('-')
                && key.len() <= 48
                && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                key
            } else {
                "argument"
            };
            return Err(format!(
                "Unsupported {label} for this {} profile. Check the supported options and quote text with spaces.",
                tab.label()
            ));
        };
        let value = if matches!(kind, Switch) {
            if inline.is_some() {
                return Err(format!("{name} takes no value."));
            }
            String::new()
        } else {
            inline
                .map(str::to_owned)
                .or_else(|| words.next())
                .filter(|v| kind.accepts(v))
                .ok_or_else(|| format!("Expected {name}{}.", kind.hint()))?
        };
        if values.insert(name, value).is_some() {
            return Err(format!("Specify {name} only once."));
        }
    }
    for (a, b) in [
        ("--flash-attn", "--no-flash-attn"),
        ("--temperature-inc", "--no-fallback"),
    ] {
        if values.contains_key(a) && values.contains_key(b) {
            return Err(format!("Choose either {a} or {b}."));
        }
    }
    if values.contains_key("--max-active-paths")
        && values.get("--decoding-method").map(String::as_str) != Some("modified_beam_search")
    {
        return Err("--max-active-paths requires --decoding-method modified_beam_search.".into());
    }
    Ok(values)
}

pub(crate) fn command(
    tab: Tab,
    runtime: Option<&ModelRuntime>,
    params: &ModelInferenceParams,
) -> Result<Vec<String>, AsrError> {
    let mut values = parse(tab, runtime, &params.runtime_args).map_err(AsrError::Inference)?;
    if params.cpu_threads > 0 && matches!(tab, Tab::OnnxLocal | Tab::Qwen) {
        values
            .entry(if tab == Tab::Qwen {
                "-t"
            } else {
                "--num-threads"
            })
            .or_insert_with(|| params.cpu_threads.to_string());
    }
    let mut args = vec![];
    for (name, value) in values {
        if tab == Tab::OnnxLocal {
            args.push(format!("{name}={value}"));
        } else {
            args.push(name.into());
            if !value.is_empty() {
                args.push(value);
            }
        }
    }
    Ok(args)
}

pub(crate) fn cloud(params: &ModelInferenceParams) -> Result<Values, AsrError> {
    let mut values =
        parse(Tab::CloudOpenAi, None, &params.runtime_args).map_err(AsrError::Inference)?;
    add_prompt(&mut values, params);
    Ok(values)
}

fn add_prompt(values: &mut Values, params: &ModelInferenceParams) {
    if let Some(prompt) = params
        .initial_prompt
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        values
            .entry("--prompt")
            .or_insert_with(|| prompt.to_owned());
    }
}

#[cfg(not(feature = "whisper-cpp"))]
pub(crate) struct Whisper {
    pub startup: Vec<String>,
    pub fields: Vec<(String, String)>,
    pub cli: Vec<String>,
}

#[cfg(not(feature = "whisper-cpp"))]
pub(crate) fn whisper(params: &ModelInferenceParams) -> Result<Whisper, AsrError> {
    let mut values =
        parse(Tab::WhisperCpp, None, &params.runtime_args).map_err(AsrError::Inference)?;
    add_prompt(&mut values, params);
    if params.cpu_threads > 0 {
        values
            .entry("--threads")
            .or_insert_with(|| params.cpu_threads.to_string());
    }
    values
        .entry("--beam-size")
        .or_insert_with(|| params.beam_size.max(1).to_string());
    values
        .entry("--best-of")
        .or_insert_with(|| params.best_of.max(1).to_string());
    values
        .entry("--temperature")
        .or_insert_with(|| params.temperature.to_string());
    let mut out = Whisper {
        startup: vec![],
        fields: vec![],
        cli: vec![],
    };
    for (name, value) in values {
        out.cli.push(name.into());
        if !value.is_empty() {
            out.cli.push(value.clone());
        }
        match name {
            "--threads" | "--processors" | "--flash-attn" | "--no-flash-attn" => {
                out.startup.push(name.into());
                if !value.is_empty() {
                    out.startup.push(value);
                }
            }
            // The server accepts --no-fallback at startup but implements this via the increment.
            "--no-fallback" => out.fields.push(("temperature_inc".into(), "0".into())),
            _ => out.fields.push((
                name[2..].replace('-', "_"),
                if value.is_empty() {
                    "true".into()
                } else {
                    value
                },
            )),
        }
    }
    Ok(out)
}

#[cfg(feature = "whisper-cpp")]
pub(crate) fn embedded(params: &ModelInferenceParams) -> Result<Values, AsrError> {
    parse(Tab::WhisperCpp, None, &params.runtime_args).map_err(AsrError::Inference)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(raw: &str) -> ModelInferenceParams {
        ModelInferenceParams {
            runtime_args: raw.into(),
            cpu_threads: 4,
            ..Default::default()
        }
    }

    #[test]
    fn profile_roundtrip_and_legacy_defaults() {
        let legacy: ModelInferenceParams =
            serde_json::from_str(r#"{"extra_args":{"cuda_major":"13"}}"#).unwrap();
        assert!(legacy.runtime_args.is_empty());
        assert_eq!(legacy.extra_args["cuda_major"], "13");
        let profile = params("--prompt 'New York'");
        let restored: ModelInferenceParams =
            serde_json::from_str(&serde_json::to_string(&profile).unwrap()).unwrap();
        assert_eq!(restored.runtime_args, profile.runtime_args);
    }

    #[test]
    fn rejects_owned_arguments_bad_values_and_conflicts() {
        for invalid in [
            "--host 0.0.0.0",
            "-m file",
            "-of out",
            "--file=a",
            "--language fr",
            "--prompt",
            "--prompt --no-fallback",
            "--prompt \"unfinished",
            "--temperature NaN",
            "-tp 1.1",
            "-bs 0",
            "-t 1 --threads 4",
            "-fa -nfa",
            "-nf -tpi 0.1",
            "-nf=true",
            "--prompt a\n-b 3",
            "-bs 2 && echo",
        ] {
            assert!(
                validate(Tab::WhisperCpp, None, invalid).is_err(),
                "{invalid}"
            );
        }
        assert!(command(Tab::Trit, None, &params("--format json")).is_err());
        assert!(command(Tab::Kyutai, None, &params("--threads 2")).is_err());
        assert!(command(Tab::Qwen, None, &params("--live")).is_err());
        assert!(command(Tab::Qwen, None, &params("--enc-window-sec 9")).is_err());
        assert!(command(Tab::OnnxLocal, None, &params("--provider cuda")).is_err());
        assert!(cloud(&params("--api-key private")).is_err());
        assert!(
            !validate(Tab::WhisperCpp, None, "--prompt two private")
                .unwrap_err()
                .contains("private")
        );
    }

    #[test]
    #[cfg(not(feature = "whisper-cpp"))]
    fn server_and_cli_share_decoding_but_only_startup_changes_require_reload() {
        let options = whisper(&params(
            r#"--prompt "New York = NYC" -bs 2 --no-fallback -sow -lpt -0.45 --temperature=0.15"#,
        ))
        .unwrap();
        assert_eq!(options.startup, whisper(&params("")).unwrap().startup);
        assert_ne!(options.startup, whisper(&params("-t 3")).unwrap().startup);
        assert_eq!(options.startup, ["--threads", "4"]);
        let fields: BTreeMap<_, _> = options.fields.into_iter().collect();
        assert_eq!(fields["beam_size"], "2");
        assert_eq!(fields["prompt"], "New York = NYC");
        assert_eq!(fields["temperature"], "0.15");
        assert_eq!(fields["split_on_word"], "true");
        assert_eq!(fields["temperature_inc"], "0");
        assert_eq!(fields["logprob_thold"], "-0.45");
        assert!(
            options
                .cli
                .windows(2)
                .any(|w| w == ["--prompt", "New York = NYC"])
        );
        assert!(options.cli.windows(2).any(|w| w == ["--beam-size", "2"]));
        assert_eq!(
            options.cli.iter().filter(|w| *w == "--beam-size").count(),
            1
        );
        assert!(options.cli.iter().any(|s| s == "--no-fallback"));
        let base = whisper(&params("")).unwrap();
        assert!(base.fields.contains(&("beam_size".into(), "3".into())));
    }

    #[cfg(feature = "whisper-cpp")]
    #[test]
    fn embedded_options_exclude_process_only_flags() {
        let options = embedded(&params("-bs 2 --prompt 'New York' -nf -ml 40")).unwrap();
        assert_eq!(options["--beam-size"], "2");
        assert_eq!(options["--prompt"], "New York");
        assert!(options.contains_key("--no-fallback"));
        assert!(embedded(&params("-p 2")).is_err());
        assert!(embedded(&params("--carry-initial-prompt")).is_err());
    }

    #[test]
    fn onnx_options_follow_graph_family() {
        use ModelRuntime::*;
        let args = |model, raw| command(Tab::OnnxLocal, Some(&model), &params(raw));
        assert_eq!(
            args(OnnxCanary, "--num-threads=3 --canary-use-pnc false").unwrap(),
            ["--canary-use-pnc=false", "--num-threads=3"]
        );
        assert!(args(OnnxCanary, "--sense-voice-use-itn true").is_err());
        assert!(args(OnnxSenseVoice, "--sense-voice-use-itn=true").is_ok());
        let beam = "--decoding-method=modified_beam_search --max-active-paths 2";
        assert!(args(OnnxZipformer, beam).is_ok());
        assert!(args(OnnxParakeet, beam).is_err());
        assert!(
            args(
                OnnxParakeet,
                "--decoding-method=greedy_search --blank-penalty 0.1"
            )
            .is_ok()
        );
        assert!(args(OnnxParaformer, beam).is_err());
        assert!(args(OnnxMoonshine, beam).is_err());
        assert!(args(OnnxNemoCtc, beam).is_err());
        assert!(args(OnnxZipformer, "--max-active-paths 2").is_err());
    }

    #[test]
    fn rust_and_cloud_profiles_use_their_own_syntax() {
        assert_eq!(
            command(
                Tab::Trit,
                None,
                &params("--precision f16 --beam=4 --no-cache")
            )
            .unwrap(),
            ["--beam", "4", "--no-cache", "--precision", "f16"]
        );
        assert_eq!(
            command(Tab::Qwen, None, &params("-S 20")).unwrap(),
            ["-S", "20", "-t", "4"]
        );
        assert_eq!(
            command(
                Tab::Qwen,
                None,
                &params("--prompt 'New York' --skip-silence --past-text yes -S 10.5 -W 2")
            )
            .unwrap(),
            [
                "--past-text",
                "yes",
                "--prompt",
                "New York",
                "--skip-silence",
                "-S",
                "10.5",
                "-W",
                "2",
                "-t",
                "4"
            ]
        );
        assert!(command(Tab::Kyutai, None, &params("")).unwrap().is_empty());
        assert!(cloud(&params("")).unwrap().is_empty());
        let mut request = params("--prompt 'New York' --temperature=0.25");
        request.initial_prompt = Some("old".into());
        let fields = cloud(&request).unwrap();
        assert_eq!(fields["--prompt"], "New York");
        assert_eq!(fields["--temperature"], "0.25");
        request.runtime_args.clear();
        assert_eq!(cloud(&request).unwrap()["--prompt"], "old");
    }
}

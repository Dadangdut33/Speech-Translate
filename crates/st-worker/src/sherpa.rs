//! One offline recognizer per process. Only the parent can submit audio, via
//! inherited pipes. A fresh stream per utterance keeps recognition independent.
mod config;
use config::Config;
use libloading::Library;
use std::ffi::{CStr, c_char, c_void};
use std::io::{self, BufRead, Read};
use std::path::Path;

type Handle = *const c_void;

struct Api {
    create: unsafe extern "C" fn(*const Config) -> Handle,
    destroy: unsafe extern "C" fn(Handle),
    stream: unsafe extern "C" fn(Handle) -> Handle,
    free_stream: unsafe extern "C" fn(Handle),
    feed: unsafe extern "C" fn(Handle, i32, *const f32, i32),
    decode: unsafe extern "C" fn(Handle, Handle),
    result: unsafe extern "C" fn(Handle) -> *const c_char,
    free_result: unsafe extern "C" fn(*const c_char),
    _library: Library,
}

impl Api {
    fn load(path: &Path) -> Result<Self, &'static str> {
        // SAFETY: Only load the selected decoder's C library in the isolated
        // worker. Check its ABI before passing a struct and own the library
        // for the full lifetime of every resolved symbol.
        unsafe {
            let lib = Library::new(path).map_err(|_| "Cannot load Sherpa C API")?;
            let version = lib
                .get::<unsafe extern "C" fn() -> *const c_char>(b"SherpaOnnxGetVersionStr")
                .map_err(|_| "Missing version")?();
            if version.is_null() || CStr::from_ptr(version).to_bytes() != b"2.0.4" {
                return Err("Unsupported Sherpa C ABI");
            }
            macro_rules! symbol {
                ($name:literal) => {
                    *lib.get(concat!("SherpaOnnx", $name).as_bytes())
                        .map_err(|_| "Incomplete Sherpa C API")?
                };
            }
            Ok(Self {
                create: symbol!("CreateOfflineRecognizer"),
                destroy: symbol!("DestroyOfflineRecognizer"),
                stream: symbol!("CreateOfflineStream"),
                free_stream: symbol!("DestroyOfflineStream"),
                feed: symbol!("AcceptWaveformOffline"),
                decode: symbol!("DecodeOfflineStream"),
                result: symbol!("GetOfflineStreamResultAsJson"),
                free_result: symbol!("DestroyOfflineStreamResultJson"),
                _library: lib,
            })
        }
    }

    fn run(&self, recognizer: Handle) -> Result<(), &'static str> {
        let mut input = io::stdin().lock();
        let mut samples = Vec::<f32>::new();
        // Sherpa diagnostics also go to stderr. Ordered markers let the
        // parent reject CUDA fallback warnings before accepting any output.
        eprintln!("ST-READY");
        loop {
            let mut len = [0u8; 4];
            if input.read_exact(&mut len).is_err() {
                return Ok(());
            }
            let n = u32::from_le_bytes(len) as usize;
            if n == 0 || n > 16000 * 3600 {
                return Err("Invalid audio length");
            }
            samples.resize(n, 0.);
            // SAFETY: f32 has no invalid bit patterns. Both processes are on
            // this host and use native byte order for the sample payload.
            let bytes =
                unsafe { std::slice::from_raw_parts_mut(samples.as_mut_ptr().cast::<u8>(), n * 4) };
            input.read_exact(bytes).map_err(|_| "Incomplete audio")?;
            // SAFETY: recognizer and samples stay alive through decoding. Each
            // successful stream and result is freed by the matching C API.
            unsafe {
                let stream = (self.stream)(recognizer);
                if stream.is_null() {
                    return Err("Stream creation failed");
                }
                (self.feed)(stream, 16000, samples.as_ptr(), n as i32);
                (self.decode)(recognizer, stream);
                let result = (self.result)(stream);
                if !result.is_null() {
                    eprintln!("ST-RESULT {}", CStr::from_ptr(result).to_string_lossy());
                    (self.free_result)(result);
                }
                (self.free_stream)(stream);
                if result.is_null() {
                    return Err("Missing transcript");
                }
            }
        }
    }
}

pub(super) fn serve(api: &str, ort: &str) -> Result<(), &'static str> {
    if !Path::new(api).is_absolute() || !Path::new(ort).is_absolute() {
        return Err("Expected absolute runtime paths");
    }
    let mut line = String::new();
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|_| "Missing options")?;
    let args: Vec<String> = serde_json::from_str(&line).map_err(|_| "Invalid options")?;
    let mut strings = Vec::new();
    let config = Config::build(&args, &mut strings)?;
    // SAFETY: Load the selected ORT before the decoder so its dependencies
    // resolve to the requested runtime. Both handles outlive the recognizer.
    let _ort = unsafe { Library::new(ort) }.map_err(|_| "Cannot load ONNX Runtime")?;
    let api = Api::load(Path::new(api))?;
    // SAFETY: The verified version uses the Config layout above. All pointer
    // fields are null, static, or owned by strings until destruction.
    let recognizer = unsafe { (api.create)(&config) };
    if recognizer.is_null() {
        return Err("Cannot initialize recognizer");
    }
    let done = api.run(recognizer);
    unsafe { (api.destroy)(recognizer) };
    done
}

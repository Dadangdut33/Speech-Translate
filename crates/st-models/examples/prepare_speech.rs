//! Manual builds use the same adapter preparation as the managed installer.
#[path = "../src/speech_adapter.rs"]
mod speech_adapter;
fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let usage = || std::io::Error::other("Expected whisper|voxtral|kyutai and checkout path");
    let mode = args.next().ok_or_else(usage)?;
    let root = args.next().ok_or_else(usage)?;
    speech_adapter::prepare(std::path::Path::new(&root), &mode)
}

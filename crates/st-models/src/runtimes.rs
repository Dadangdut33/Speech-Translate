mod assets;
mod inspect;
mod install;
pub(crate) mod onnx_cuda;
mod types;

pub(crate) use assets::release_client;
pub use assets::{
    pick_latest_release_with_asset, runtime_archive_url, runtime_versions,
    select_release_asset_for_platform,
};
pub use inspect::{
    dir_total_size_bytes, find_managed_onnx_dylib, find_managed_whisper_cli,
    find_managed_whisper_server, inspect_runtime_packs, inspect_runtime_packs_full,
    inspect_runtime_packs_with_mode, pack_dir, verify_runtime_pack,
};
pub(crate) use install::{Extraction, install_folder};
pub use install::{
    import_runtime_folder, import_speech_file, import_speech_file_with_progress,
    install_runtime_pack, install_runtime_pack_version, install_speech_binary,
    uninstall_runtime_pack,
};
pub use types::*;

#[cfg(test)]
mod tests;

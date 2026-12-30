//! Private CUDA 12 dependencies for the Microsoft ONNX Runtime GPU releases.
use super::{RuntimeInstallEvent, RuntimePackId};
use crate::nvidia::Package;
use std::path::Path;
use tokio_util::sync::CancellationToken;

pub(crate) const SUPPORTED: bool = cfg!(all(
    target_arch = "x86_64",
    any(windows, target_os = "linux")
));

#[cfg(windows)]
pub(crate) const PACKAGES: &[Package] = &[
    Package {
        url: "https://files.pythonhosted.org/packages/59/df/e7c3a360be4f7b93cee39271b792669baeb3846c58a4df6dfcf187a7ffab/nvidia_cuda_runtime_cu12-12.9.79-py3-none-win_amd64.whl",
        sha256: "8e018af8fa02363876860388bd10ccb89eb9ab8fb0aa749aaf58430a9f7c4891",
        size: 3591604,
        libraries: &["cudart64_12.dll"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/20/e2/fc9a0e985249d873150276d5afb02e39a66817fedbf1a385724393e505ed/nvidia_cublas_cu12-12.9.2.10-py3-none-win_amd64.whl",
        sha256: "623f43027d40d44ceadf0043f002bd25cf353e8f13ce90b9a87057019f560661",
        size: 553162896,
        libraries: &["cublasLt64_12.dll", "cublas64_12.dll"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/20/ee/29955203338515b940bd4f60ffdbc073428f25ef9bfbce44c9a066aedc5c/nvidia_cufft_cu12-11.4.1.4-py3-none-win_amd64.whl",
        sha256: "8e5bfaac795e93f80611f807d42844e8e27e340e0cde270dcb6c65386d795b80",
        size: 200067309,
        libraries: &["cufft64_11.dll"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/52/de/823919be3b9d0ccbf1f784035423c5f18f4267fb0123558d58b813c6ec86/nvidia_cuda_nvrtc_cu12-12.9.86-py3-none-win_amd64.whl",
        sha256: "72972ebdcf504d69462d3bcd67e7b81edd25d0fb85a2c46d3ea3517666636349",
        size: 76408187,
        libraries: &["nvrtc-builtins64_129.dll", "nvrtc64_120_0.dll"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/c4/e3/1c5eac24344126324e9c9a58d6a7be2db624d71dae7d73c26cc3a9c6a6f2/nvidia_cudnn_cu12-9.14.0.64-py3-none-win_amd64.whl",
        sha256: "c06ac5ea9e199bcee41f27615d50110ab21fd5318f69770cc9ca40cf0a9528e8",
        size: 633459136,
        libraries: &[
            "cudnn64_9.dll",
            "cudnn_graph64_9.dll",
            "cudnn_ops64_9.dll",
            "cudnn_cnn64_9.dll",
            "cudnn_adv64_9.dll",
            "cudnn_heuristic64_9.dll",
            "cudnn_engines_precompiled64_9.dll",
            "cudnn_engines_runtime_compiled64_9.dll",
        ],
    },
];
#[cfg(not(windows))]
pub(crate) const PACKAGES: &[Package] = &[
    Package {
        url: "https://files.pythonhosted.org/packages/46/0c/c75bbfb967457a0b7670b8ad267bfc4fffdf341c074e0a80db06c24ccfd4/nvidia_nvjitlink_cu12-12.9.86-py3-none-manylinux2010_x86_64.manylinux_2_12_x86_64.whl",
        sha256: "e3f1171dbdc83c5932a45f0f4c99180a70de9bd2718c1ab77d14104f6d7147f9",
        size: 39748338,
        libraries: &["libnvJitLink.so.12"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/bc/46/a92db19b8309581092a3add7e6fceb4c301a3fd233969856a8cbf042cd3c/nvidia_cuda_runtime_cu12-12.9.79-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl",
        sha256: "25bba2dfb01d48a9b59ca474a1ac43c6ebf7011f1b0b8cc44f54eb6ac48a96c3",
        size: 3493179,
        libraries: &["libcudart.so.12"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/cb/c0/0a517bfe63ccd3b92eb254d264e28fca3c7cab75d07daea315250fb1bf73/nvidia_cublas_cu12-12.9.2.10-py3-none-manylinux_2_27_x86_64.whl",
        sha256: "e4f53a8ca8c5d6e8c492d0d0a3d565ecb59a751b19cfdaa4f6da0ab2104c1702",
        size: 581240110,
        libraries: &["libcublasLt.so.12", "libcublas.so.12"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/95/f4/61e6996dd20481ee834f57a8e9dca28b1869366a135e0d42e2aa8493bdd4/nvidia_cufft_cu12-11.4.1.4-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl",
        sha256: "c67884f2a7d276b4b80eb56a79322a95df592ae5e765cf1243693365ccab4e28",
        size: 200877592,
        libraries: &["libcufft.so.11"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/b8/85/e4af82cc9202023862090bfca4ea827d533329e925c758f0cde964cb54b7/nvidia_cuda_nvrtc_cu12-12.9.86-py3-none-manylinux2010_x86_64.manylinux_2_12_x86_64.whl",
        sha256: "210cf05005a447e29214e9ce50851e83fc5f4358df8b453155d5e1918094dcb4",
        size: 89568129,
        libraries: &["libnvrtc-builtins.so.12.9", "libnvrtc.so.12"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/4e/15/9104f2882a9eb44ff8fa352f8510d59517426477a0fa08ea45509362784d/nvidia_cudnn_cu12-9.14.0.64-py3-none-manylinux_2_27_x86_64.whl",
        sha256: "f7c123b5b35afba2134ea25b8e89a902eb0b46fabad722c3cbe10ac1302afc9b",
        size: 647135842,
        libraries: &[
            "libcudnn.so.9",
            "libcudnn_graph.so.9",
            "libcudnn_ops.so.9",
            "libcudnn_cnn.so.9",
            "libcudnn_adv.so.9",
            "libcudnn_heuristic.so.9",
            "libcudnn_engines_precompiled.so.9",
            "libcudnn_engines_runtime_compiled.so.9",
        ],
    },
];
pub(crate) const LABELS: &[&str] = &[
    #[cfg(not(windows))]
    "NVIDIA nvJitLink",
    "NVIDIA CUDA runtime",
    "NVIDIA cuBLAS",
    "NVIDIA cuFFT",
    "NVIDIA NVRTC",
    "NVIDIA cuDNN",
];

pub(super) fn managed(marker: &super::RuntimeMarker) -> bool {
    marker.pack_id == RuntimePackId::OnnxGpu.as_str()
        && marker
            .source_url
            .starts_with("https://github.com/microsoft/onnxruntime/releases/download/")
}

pub(crate) fn managed_library(library: &Path) -> bool {
    // The installer searches at most four subfolders below the marker.
    library.ancestors().skip(1).take(5).any(|dir| {
        super::inspect::read_marker(dir)
            .is_some_and(|marker| managed(&marker) && dir.join(marker.primary_file) == library)
    })
}

pub(crate) const PROVIDER: &str = if cfg!(windows) {
    "onnxruntime_providers_cuda.dll"
} else {
    "libonnxruntime_providers_cuda.so"
};

pub(crate) fn missing(library: &Path) -> Option<&'static str> {
    if !SUPPORTED {
        return None;
    }
    let folder = library.parent()?;
    std::iter::once(PROVIDER)
        .chain(PACKAGES.iter().flat_map(|p| p.libraries.iter().copied()))
        .find(|name| {
            !folder
                .join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() > 0)
        })
}

pub(super) async fn stage(
    staging: &Path,
    client: reqwest::Client,
    cancel: &CancellationToken,
    tx: tokio::sync::mpsc::UnboundedSender<RuntimeInstallEvent>,
) -> Result<(), String> {
    let library = super::inspect::find_primary_file_in_dir(staging, RuntimePackId::OnnxGpu, 4)
        .ok_or("The GPU archive is missing ONNX Runtime.")?;
    let folder = library.parent().ok_or("No runtime directory.")?;
    crate::nvidia::download_libraries(
        "onnx-gpu",
        PACKAGES,
        LABELS,
        folder,
        client,
        cancel,
        move |progress| {
            let _ = tx.send(RuntimeInstallEvent::Progress(progress));
        },
    )
    .await
    .map_err(|e| format!("ONNX CUDA setup failed. {e}"))?;
    if let Some(file) = missing(&library) {
        return Err(format!("ONNX GPU setup is missing {file}."));
    }
    Ok(())
}

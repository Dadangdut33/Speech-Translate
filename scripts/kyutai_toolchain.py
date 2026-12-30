"""Private, checksum-pinned CUDA build tools. Never modify the system installation."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipfile

BASE = "https://developer.download.nvidia.com/compute/cuda/redist/"
MANIFEST = "redistrib_12.6.3.json"
MANIFEST_SHA256 = "9c598598457a6463eb92889080c16b2b9dc04150e501b8bfc1536d403ba70aaf"
COMPONENTS = ("cuda_cccl", "cuda_cudart", "cuda_nvcc", "cuda_nvrtc", "libcublas", "libcurand")


def verified_download(cache: Path, relative: str, expected: str, *, url: str | None = None) -> Path:
    cache.mkdir(parents=True, exist_ok=True)
    dest = cache / Path(relative).name
    if dest.is_file():
        with dest.open("rb") as f:
            if hashlib.file_digest(f, "sha256").hexdigest() == expected:
                return dest
    print(f"Downloading {dest.name}", flush=True)
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as f:
        part = Path(f.name)
    try:
        with urllib.request.urlopen(url or BASE + relative, timeout=120) as response, part.open("wb") as f:
            shutil.copyfileobj(response, f, 1024 * 1024)
        with part.open("rb") as f:
            if hashlib.file_digest(f, "sha256").hexdigest() != expected:
                raise SystemExit(f"Checksum mismatch for {dest.name}")
        part.replace(dest)
        return dest
    finally:
        part.unlink(missing_ok=True)


def private_cuda(cache: Path, platform: str) -> Path:
    cache.mkdir(parents=True, exist_ok=True)
    manifest = json.loads(verified_download(cache, MANIFEST, MANIFEST_SHA256).read_bytes())
    root = cache / platform
    for name in COMPONENTS:
        pkg = manifest[name][platform]
        stamp = root / (name + ".sha256")
        if stamp.exists() and stamp.read_text() == pkg["sha256"]:
            continue
        archive = verified_download(cache, pkg["relative_path"], pkg["sha256"])
        with tempfile.TemporaryDirectory(dir=cache) as tmp:
            if archive.suffix == ".zip":
                with zipfile.ZipFile(archive) as z:
                    z.extractall(tmp)
            else:
                with tarfile.open(archive) as tar:
                    tar.extractall(tmp, filter="data")
            folder, = Path(tmp).iterdir()
            # NVIDIA's Linux archives contain relative library symlinks. Remove
            # only overlapping symlinks so an interrupted extraction can resume.
            if root.exists():
                for path in folder.rglob("*"):
                    existing = root / path.relative_to(folder)
                    if path.is_symlink() and existing.is_symlink():
                        existing.unlink()
            shutil.copytree(folder, root, dirs_exist_ok=True, symlinks=True)
            stamp.write_text(pkg["sha256"])
    return root


def _normalize_windows_path_key(env: dict[str, str]) -> str:
    """Collapse any case variants of PATH (e.g. 'Path' + 'PATH') into a single 'PATH' key."""
    path_keys = [k for k in env if k.upper() == "PATH"]
    value = ""
    for k in path_keys:
        if env[k] and not value:
            value = env[k]
        if k != "PATH":
            del env[k]
    env["PATH"] = value
    return value


def ensure_msvc_linker(env: dict[str, str]) -> dict[str, str]:
    """Ensure MSVC's bin dir precedes Git Bash / MSYS2 /usr/bin so GNU link.exe never shadows MSVC link.exe."""
    path_val = _normalize_windows_path_key(env)
    cl = shutil.which("cl", path=path_val)
    if not cl:
        return env
    vc_bin = str(Path(cl).resolve().parent)
    vc_bin_norm = os.path.normcase(os.path.normpath(vc_bin))
    entries = [p for p in path_val.split(os.pathsep) if p]
    filtered = [p for p in entries if os.path.normcase(os.path.normpath(p)) != vc_bin_norm]
    env["PATH"] = os.pathsep.join([vc_bin, *filtered])
    msvc_link = Path(vc_bin) / "link.exe"
    if msvc_link.is_file():
        env.setdefault("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER", str(msvc_link))
        env.setdefault("CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_LINKER", str(msvc_link))
    return env


def build_env() -> dict[str, str]:
    env = os.environ.copy()
    env.setdefault("CMAKE_POLICY_VERSION_MINIMUM", "3.5")
    if sys.platform != "win32":
        return env
    env.setdefault("CMAKE_GENERATOR", "Ninja")
    path_val = _normalize_windows_path_key(env)
    if not all(shutil.which(tool, path=path_val) for tool in ("cl", "ninja", "cmake")):
        vswhere = Path(env["PROGRAMFILES(X86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
        if not vswhere.is_file():
            raise SystemExit("Install Visual Studio C++ Build Tools with CMake and Ninja.")
        vs = subprocess.check_output([str(vswhere), "-latest", "-products", "*", "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath"], text=True).strip()
        if not vs:
            raise SystemExit("Install the Visual Studio x64 C++ build tools.")
        # Import the x64 developer environment only in our build subprocesses.
        env["ST_VS_ROOT"] = vs
        output = subprocess.check_output(
            r'cmd.exe /d /u /c call "%ST_VS_ROOT%\Common7\Tools\VsDevCmd.bat" -arch=x64 -host_arch=x64 >nul && set',
            env=env, encoding="utf-16-le")
        env.update({k.upper(): v for line in output.splitlines()
                    for k, sep, v in [line.partition("=")] if k and sep})
    return ensure_msvc_linker(env)


def cuda_env(env: dict[str, str], cache: Path) -> dict[str, str]:
    env = env.copy()
    windows = sys.platform == "win32"
    nvcc = shutil.which("nvcc", path=env["PATH"])
    if nvcc and "release 12.6," in subprocess.check_output([nvcc, "--version"], text=True, env=env):
        root = Path(nvcc).resolve().parents[1]
    else:
        print("Using private CUDA 12.6 build tools (first download about 750 MB).", flush=True)
        root = private_cuda(cache, "windows-x86_64" if windows else "linux-x86_64")
    env.update(CUDA_ROOT=str(root), CUDA_HOME=str(root), CUDA_PATH=str(root), CUDA_COMPUTE_CAP="80")
    env["PATH"] = str(root / "bin") + os.pathsep + env["PATH"]
    if windows and env.get("VCTOOLSVERSION", "").startswith("14.5"):
        # CUDA 12.6 predates the VS 2026 host compiler. Candle uses nvcc to emit PTX only.
        # nvcc cannot parse newer STL static assertions. Limit the older headers
        # to nvcc so the host worker and SentencePiece use the installed toolset.
        archive = verified_download(cache, "stl.zip",
            "d39db3641f3f0f1bb84a1863a21e52416e4bbc67b8ef60c51420a386ed69e826",
            url="https://codeload.github.com/microsoft/STL/zip/refs/tags/vs-2022-17.10")
        prefix = "STL-vs-2022-17.10/stl/inc/"
        with zipfile.ZipFile(archive) as z:
            z.extractall(cache, [name for name in z.namelist() if name.startswith(prefix)])
        flags = ("-allow-unsupported-compiler -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH "
                 f'-D_ENABLE_EXTENDED_ALIGNED_STORAGE --use-local-env -I"{cache / prefix}"')
        env["NVCC_PREPEND_FLAGS"] = (env.get("NVCC_PREPEND_FLAGS", "") + " " + flags).strip()
    if not windows:
        env["LIBRARY_PATH"] = os.pathsep.join([str(root / "lib"), str(root / "lib/stubs"), env.get("LIBRARY_PATH", "")])
    return env

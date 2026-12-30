"""Build native Kyutai workers next to Speech Translate. No model or CUDA DLLs are copied."""

import argparse
import platform
import shutil
import subprocess
import sys
from pathlib import Path

if __package__:
    from .kyutai_toolchain import build_env, cuda_env
else:
    from kyutai_toolchain import build_env, cuda_env

PROJECT = Path(__file__).resolve().parents[1] / "runtimes" / "kyutai"


def build(output: Path, cuda: bool) -> None:
    machine = platform.machine().lower()
    metal = sys.platform == "darwin" and machine in ("arm64", "aarch64")
    if cuda and (sys.platform not in ("win32", "linux") or machine not in ("x86_64", "amd64")):
        raise SystemExit("CUDA builds require Windows x64 or Linux x64")
    output.mkdir(parents=True, exist_ok=True)
    env = build_env()
    ext = ".exe" if sys.platform == "win32" else ""
    target = PROJECT / "target"
    cmd = [
        "cargo", "build", "--locked", "--release", "--manifest-path",
        str(PROJECT / "Cargo.toml"), "--target-dir", str(target),
    ]
    source = target / "release" / ("st-kyutai" + ext)
    cpu = output / source.name
    subprocess.run(cmd + (["--features", "metal"] if metal else []), env=env, check=True)
    shutil.copy2(source, cpu)
    subprocess.run([str(cpu.resolve()), "cpu", "--probe"], check=True)
    shutil.copy2(PROJECT / "LICENSE-MIT", output / "LICENSE-Kyutai.txt")
    if cuda:
        # Use a separate target so a CUDA build never overwrites the CPU worker.
        env = cuda_env(env, target / "cuda-12.6.3")
        cuda_target = target / "cuda-worker"
        source = cuda_target / "release" / source.name
        subprocess.run(cmd[:-1] + [str(cuda_target), "--features", "cuda"], env=env, check=True)
        # Release runners have no GPU. Check dependencies without loading the driver.
        if sys.platform == "linux":
            deps = subprocess.check_output(["readelf", "-d", str(source)], text=True)
            if "libnvrtc.so" in deps or "libcudart.so" in deps:
                raise SystemExit("Unexpected CUDA worker dependencies\n" + deps)
        shutil.copy2(source, output / ("st-kyutai-cuda" + ext))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cuda", action="store_true", help="also build the optional CUDA worker")
    args = parser.parse_args()
    build(args.output, args.cuda)

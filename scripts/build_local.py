#!/usr/bin/env python3
"""Local build, Kyutai dev staging, portable bundle, wheel, and Windows installer helper.

Examples:
  # Stage bundled Kyutai worker(s) next to target/debug for `cargo run -p st-app`:
  python scripts/build_local.py dev-kyutai
  python scripts/build_local.py dev-kyutai --cpu-only

  # Build release binaries + portable folder + Windows Inno Setup installer:
  python scripts/build_local.py release --installer

  # Full local release matching CI (binaries + Kyutai + zip + wheel + installer):
  python scripts/build_local.py release --zip --wheel --installer --version 2.0.0-alpha.1
"""

from __future__ import annotations

import argparse
import os
import platform
import shlex
import shutil
import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def workspace_version() -> str:
    with (ROOT / "Cargo.toml").open("rb") as f:
        return tomllib.load(f)["workspace"]["package"]["version"]


def detect_target() -> tuple[str, str, str]:
    machine = platform.machine().lower()
    if sys.platform == "win32":
        return ("windows-x64", "win_amd64", ".exe")
    if sys.platform == "darwin":
        if machine in ("arm64", "aarch64"):
            return ("macos-arm64", "macosx_14_0_arm64", "")
        return ("macos-x64", "macosx_14_0_x86_64", "")
    return ("linux-x64", "linux_x86_64", "")


def run(cmd: list[str], env: dict[str, str] | None = None) -> None:
    display = subprocess.list2cmdline(cmd) if os.name == "nt" else shlex.join(cmd)
    print(f"+ {display}", flush=True)
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)


def wheel_python() -> str:
    """Reuse an equipped interpreter or bootstrap only the local wheel builder."""

    def ready(python: str) -> bool:
        probe = (
            "from importlib.metadata import version; from packaging.version import Version; "
            "import wheel; "
            "raise SystemExit(version('wheel') != '0.48.0' or Version(version('packaging')) < Version('24'))"
        )
        try:
            result = subprocess.run([python, "-c", probe], stderr=subprocess.DEVNULL, cwd=ROOT)
        except OSError:
            return False  # The cached interpreter may have moved after a Python upgrade.
        return result.returncode == 0

    if ready(sys.executable):
        return sys.executable
    env_dir = ROOT / "target" / "wheel-venv"
    python = env_dir / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
    if python.is_file() and ready(str(python)):
        return str(python)
    print(f"Preparing wheel dependencies in {env_dir}", flush=True)
    try:
        run([sys.executable, "-m", "venv", str(env_dir)])
        run([str(python), "-m", "pip", "install", "wheel==0.48.0", "packaging>=24"])
    except (OSError, subprocess.CalledProcessError) as exc:
        raise SystemExit(
            "Could not prepare the wheel environment. Check Python venv support and pip access, "
            'or run python -m pip install "wheel==0.48.0" "packaging>=24" in a virtual environment. '
            "Omit --wheel for an archive or installer only."
        ) from exc
    if not ready(str(python)):
        raise SystemExit(f"Wheel dependencies are unavailable in {env_dir}. Check the pip output above.")
    return str(python)


def bundle_media_tools(stage: Path) -> None:
    """Use MSYS2 on Windows. The system bash.exe may launch WSL instead."""
    script = "scripts/bundle-media-tools.sh"
    output = stage.relative_to(ROOT).as_posix()
    if sys.platform != "win32":
        bash = shutil.which("bash")
        if not bash:
            raise SystemExit("Bundling FFmpeg and FFprobe requires Bash. See the README local build guide.")
        run([bash, script, output])
        return

    roots = [ROOT / "target/media-build/msys64", Path(r"C:\msys64")]
    if pacman := shutil.which("pacman.exe"):
        roots.insert(0, Path(pacman).parent.parent.parent)
    if configured := os.environ.get("MSYS2_ROOT"):
        roots = [Path(configured)]
    for root in roots:
        bash = root / "usr/bin/bash.exe"
        required = [bash, root / "ucrt64/bin/gcc.exe", root / "usr/bin/make.exe"]
        if all(tool.is_file() for tool in required):
            env = dict(os.environ, MSYSTEM="UCRT64", CHERE_INVOKING="1")
            run([str(bash), "-lc", 'exec bash "$1" "$2"', "bundle", script, output], env=env)
            return
    raise SystemExit(
        "Bundling FFmpeg and FFprobe requires MSYS2 UCRT64 with GCC and Make. "
        "See the README local build guide. Set MSYS2_ROOT for a custom installation. "
        "For a ZIP or installer using media tools on PATH, omit --wheel and --media-tools."
    )


def find_iscc() -> str | None:
    found = shutil.which("iscc")
    if found:
        return found
    for candidate in [
        Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Inno Setup 7" / "ISCC.exe",
        Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Inno Setup 6" / "ISCC.exe",
        Path(os.environ.get("LOCALAPPDATA", "")) / "Programs" / "Inno Setup 6" / "ISCC.exe",
    ]:
        if candidate.is_file():
            return str(candidate)
    return None


def use_cuda(args: argparse.Namespace) -> bool:
    supported = sys.platform in ("win32", "linux") and platform.machine().lower() in ("amd64", "x86_64")
    if args.cuda and not supported:
        raise SystemExit("Kyutai CUDA requires Windows or Linux x64")
    return supported and not args.cpu_only


def build_workers(out_dir: Path, cuda: bool) -> None:
    cmd = [sys.executable, "-B", str(ROOT / "scripts" / "build_kyutai.py"), str(out_dir)]
    if cuda:
        cmd.append("--cuda")
    run(cmd)


def worker_options(parser: argparse.ArgumentParser) -> None:
    choice = parser.add_mutually_exclusive_group()
    choice.add_argument("--cpu-only", action="store_true", help="Skip the optional CUDA worker and toolkit download")
    choice.add_argument("--cuda", action="store_true", help="Require CUDA (default on Windows and Linux x64)")


def cmd_dev_kyutai(args: argparse.Namespace) -> None:
    out_dir = ROOT / "target" / ("release" if args.release else "debug")
    build_workers(out_dir, use_cuda(args))
    print(f"\nStaged Kyutai worker(s) into {out_dir}")


def cmd_release(args: argparse.Namespace) -> None:
    target_name, wheel_platform, bin_ext = detect_target()
    version = args.version or workspace_version()
    stage = ROOT / "dist" / f"speech-translate-{target_name}"

    cuda = use_cuda(args)
    if args.cpu_only and args.wheel and wheel_platform in ("win_amd64", "linux_x86_64"):
        raise SystemExit("The x64 wheel includes the CUDA worker. Omit --cpu-only to build it.")
    if args.wheel and wheel_platform == "macosx_14_0_x86_64":
        raise SystemExit("macOS wheels require Apple Silicon. Omit --wheel to build an Intel archive.")
    if args.installer and sys.platform != "win32":
        raise SystemExit("--installer is only supported on Windows (Inno Setup)")
    iscc = find_iscc() if args.installer else None
    if args.installer and not iscc:
        raise SystemExit("Inno Setup (ISCC.exe) not found. Run winget install JRSoftware.InnoSetup.")

    # Prepare packaging prerequisites before starting a potentially long Cargo build.
    python = wheel_python() if args.wheel else None
    if args.clean and stage.exists():
        shutil.rmtree(stage)
    stage.mkdir(parents=True, exist_ok=True)
    tools = [stage / "media-tools" / (name + bin_ext) for name in ("ffmpeg", "ffprobe")]
    if args.media_tools or (args.wheel and not all(tool.is_file() for tool in tools)):
        print("Building bundled FFmpeg and FFprobe for the portable folder.", flush=True)
        bundle_media_tools(stage)
        for tool in tools:
            if not tool.is_file():
                raise SystemExit(f"Missing bundled media tool after build: {tool}")

    # Build release binaries
    if not args.skip_cargo:
        cargo_cmd = ["cargo", "build", "--release", "-p", "st-app", "-p", "st-cli", "-p", "st-worker"]
        if args.locked:
            cargo_cmd.insert(2, "--locked")
        run(cargo_cmd)

    # Build beside the desktop executable, then copy both workers into the package.
    rel_dir = ROOT / "target" / "release"
    build_workers(rel_dir, cuda)
    for name in ("st-kyutai", "st-kyutai-cuda"):
        dest = stage / f"{name}{bin_ext}"
        if name == "st-kyutai-cuda" and not cuda:
            dest.unlink(missing_ok=True)
        else:
            shutil.copy2(rel_dir / dest.name, dest)
    shutil.copy2(rel_dir / "LICENSE-Kyutai.txt", stage / "LICENSE-Kyutai.txt")

    # Stage binaries, assets, and license
    for name in ("speech-translate", "stctl", "st-worker"):
        src = rel_dir / f"{name}{bin_ext}"
        if not src.is_file():
            raise SystemExit(f"Missing release binary: {src}")
        shutil.copy2(src, stage / src.name)

    assets_dst = stage / "assets"
    if assets_dst.exists():
        shutil.rmtree(assets_dst)
    shutil.copytree(ROOT / "assets", assets_dst)
    shutil.copy2(ROOT / "LICENSE", stage / "LICENSE")

    outputs: list[Path] = [stage]

    # Optional archive (.zip / .tar.gz)
    if args.zip:
        if sys.platform == "win32":
            archive = ROOT / "dist" / f"speech-translate-{target_name}.zip"
            with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
                for p in stage.rglob("*"):
                    if p.is_file():
                        zf.write(p, p.relative_to(ROOT / "dist"))
            outputs.append(archive)
        else:
            archive = ROOT / "dist" / f"speech-translate-{target_name}.tar.gz"
            with tarfile.open(archive, "w:gz") as tf:
                tf.add(stage, arcname=stage.name)
            outputs.append(archive)

    # Optional Python wheel
    if python:
        run([
            python,
            str(ROOT / "scripts" / "build_wheel.py"),
            str(stage),
            version,
            wheel_platform,
            str(ROOT / "dist"),
        ])
        outputs.extend(sorted((ROOT / "dist").glob("*.whl")))

    # Optional Windows Inno Setup installer
    if iscc:
        run([iscc, f"/DAppVersion={version}", str(ROOT / "packaging" / "windows" / "speech_translate.iss")])
        outputs.append(ROOT / "dist" / "speech-translate-windows-x64-setup.exe")

    print("\nBuild complete! Produced artifacts:")
    for item in outputs:
        print(f"  - {item}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    p_dev = sub.add_parser("dev-kyutai", help="Build and copy st-kyutai worker(s) into target/debug (or target/release)")
    worker_options(p_dev)
    p_dev.add_argument("--release", action="store_true", help="Copy into target/release instead of target/debug")
    p_dev.set_defaults(func=cmd_dev_kyutai)

    p_rel = sub.add_parser("release", help="Build release binaries, stage portable bundle, and optionally package zip/wheel/installer")
    p_rel.add_argument("--version", default=None, help="Version string (defaults to Cargo.toml workspace version)")
    p_rel.add_argument("--locked", action="store_true", help="Pass --locked to cargo build")
    p_rel.add_argument("--skip-cargo", action="store_true", help="Skip cargo build and reuse existing target/release binaries")
    p_rel.add_argument("--clean", action="store_true", help="Clean dist staging folder before copying")
    p_rel.add_argument("--kyutai", action="store_true", help=argparse.SUPPRESS)  # legacy spelling
    worker_options(p_rel)
    p_rel.add_argument("--media-tools", action="store_true", help="Run scripts/bundle-media-tools.sh (requires MSYS2 on Windows)")
    p_rel.add_argument("--zip", action="store_true", help="Create portable .zip (Windows) or .tar.gz (Linux/macOS)")
    p_rel.add_argument("--wheel", action="store_true", help="Build a wheel, preparing Python dependencies and missing media tools automatically")
    p_rel.add_argument("--installer", action="store_true", help="Build Windows Inno Setup installer (requires ISCC.exe)")
    p_rel.set_defaults(func=cmd_release)

    args = parser.parse_args()
    try:
        args.func(args)
    except subprocess.CalledProcessError as exc:
        raise SystemExit(f"Build step failed (exit {exc.returncode}): {exc.cmd[0]}. See output above.") from exc


if __name__ == "__main__":
    main()

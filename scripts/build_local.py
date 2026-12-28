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


def run(cmd: list[str], cwd: Path = ROOT, env: dict[str, str] | None = None) -> None:
    print(f"+ {' '.join(cmd)}", flush=True)
    subprocess.run(cmd, cwd=cwd, env=env, check=True)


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

    if args.cpu_only and args.wheel and wheel_platform in ("win_amd64","linux_x86_64"):
        raise SystemExit("The x64 wheel includes the CUDA worker. Omit --cpu-only to build it.")
    if args.clean and stage.exists():
        shutil.rmtree(stage)
    stage.mkdir(parents=True, exist_ok=True)

    # 1. Build release binaries
    if not args.skip_cargo:
        cargo_cmd = ["cargo", "build", "--release", "-p", "st-app", "-p", "st-cli", "-p", "st-worker"]
        if args.locked:
            cargo_cmd.insert(2, "--locked")
        run(cargo_cmd)

    # 2. Optional portable media tools
    if args.media_tools:
        bash = shutil.which("bash")
        if not bash:
            raise SystemExit("bash not found on PATH (use MSYS2 UCRT64 on Windows for --media-tools)")
        run([bash, str(ROOT / "scripts" / "bundle-media-tools.sh"), str(stage)])

    # Build beside the desktop executable, then copy both workers into the package.
    rel_dir = ROOT / "target" / "release"
    cuda = use_cuda(args)
    build_workers(rel_dir, cuda)
    for name in ("st-kyutai", "st-kyutai-cuda"):
        dest = stage / f"{name}{bin_ext}"
        if name == "st-kyutai-cuda" and not cuda:
            dest.unlink(missing_ok=True)
        else:
            shutil.copy2(rel_dir / dest.name, dest)
    shutil.copy2(rel_dir / "LICENSE-Kyutai.txt", stage / "LICENSE-Kyutai.txt")

    # 4. Stage binaries, assets, and license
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

    # 5. Optional archive (.zip / .tar.gz)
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

    # 6. Optional Python wheel
    if args.wheel:
        run([
            sys.executable,
            str(ROOT / "scripts" / "build_wheel.py"),
            str(stage),
            version,
            wheel_platform,
            str(ROOT / "dist"),
        ])
        outputs.extend(sorted((ROOT / "dist").glob("*.whl")))

    # 7. Optional Windows Inno Setup installer
    if args.installer:
        if sys.platform != "win32":
            raise SystemExit("--installer is only supported on Windows (Inno Setup)")
        iscc = find_iscc()
        if not iscc:
            raise SystemExit(
                "Inno Setup (ISCC.exe) not found. Install via `winget install JRSoftware.InnoSetup` "
                "or `choco install innosetup`."
            )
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
    p_rel.add_argument("--wheel", action="store_true", help="Build Python wheel via scripts/build_wheel.py")
    p_rel.add_argument("--installer", action="store_true", help="Build Windows Inno Setup installer (requires ISCC.exe)")
    p_rel.set_defaults(func=cmd_release)

    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()

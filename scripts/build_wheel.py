"""Package a staged portable release for pipx and uvx. Run on the target OS."""

import argparse
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from packaging.version import Version


def build(stage: Path, version: str, platform: str, output: Path) -> None:
    version = str(Version(version))
    ext = ".exe" if platform == "win_amd64" else ""
    for binary in (
        "speech-translate",
        "stctl",
        "st-worker",
        "st-kyutai",
        *(("st-kyutai-cuda",) if platform in ("win_amd64", "linux_x86_64") else ()),
        "media-tools/ffmpeg",
        "media-tools/ffprobe",
    ):
        if not (stage / (binary + ext)).is_file():
            raise FileNotFoundError(stage / (binary + ext))
    if not (stage / "assets/changelog.txt").is_file():
        raise FileNotFoundError(stage / "assets/changelog.txt")

    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temp:
        root = Path(temp)
        package = root / "speech_translate"
        shutil.copytree(stage, package)
        launcher = Path(__file__).resolve().parents[1] / "packaging/python/launcher.py"
        shutil.copyfile(launcher, package / "__init__.py")
        info = root / f"speech_translate-{version}.dist-info"
        info.mkdir()
        (info / "METADATA").write_text(
            "Metadata-Version: 2.1\n"
            "Name: speech-translate\n"
            f"Version: {version}\n"
            "Summary: Native Speech Translate desktop app and command line tools\n"
            "Requires-Python: >=3.9\n",
            encoding="utf-8",
        )
        (info / "WHEEL").write_text(
            "Wheel-Version: 1.0\n"
            "Generator: Speech Translate release workflow\n"
            "Root-Is-Purelib: false\n"
            f"Tag: py3-none-{platform}\n",
            encoding="utf-8",
        )
        (info / "entry_points.txt").write_text(
            "[console_scripts]\n"
            "speech-translate = speech_translate:desktop\n"
            "stctl = speech_translate:cli\n",
            encoding="utf-8",
        )
        subprocess.run(
            [sys.executable, "-m", "wheel", "pack", str(root), "-d", str(output)],
            check=True,
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=Path)
    parser.add_argument("version")
    parser.add_argument(
        "platform", choices=["win_amd64", "linux_x86_64", "macosx_14_0_arm64"]
    )
    parser.add_argument("output", type=Path)
    options = parser.parse_args()
    build(options.stage, options.version, options.platform, options.output)

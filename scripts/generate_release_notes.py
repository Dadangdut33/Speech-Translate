"""Create the draft release body and checksums from the packaged artifacts."""

import argparse
import hashlib
import re
import shutil
import subprocess
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
CHANGELOG = ROOT / "assets/changelog.txt"
HEADER = re.compile(r"^\[[Vv]([^\s\]]+)(?:\s+([^\]]+))?\]$")
PLATFORMS = (
    ("Windows x64", "windows-x64.zip", "win_amd64"),
    ("Linux x64", "linux-x64.tar.gz", "linux_x86_64"),
    ("macOS 14+ on Apple silicon", "macos-arm64.tar.gz", "macosx_14_0_arm64"),
)


def section(tag: str, changelog: Path) -> tuple[str, list[str]]:
    """Return only the requested version, including its prerelease suffix."""
    title, bullets = "", []
    matched = False
    for raw in changelog.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if heading := HEADER.fullmatch(line):
            if matched:
                break
            matched = heading[1] == tag.lstrip("vV")
            if matched:
                title = heading[2] or ""
        elif matched and line.startswith("- "):
            bullets.append(line)
    return title, bullets


def git(*args: str) -> str:
    result = subprocess.run(
        ["git", *args],
        cwd=ROOT,
        check=False,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
    )
    return result.stdout.strip() if result.returncode == 0 else ""


def previous_tag(tag: str) -> str:
    # The Python releases used bare numbers (including four-part versions).
    revision = tag + "^" if git("tag", "--list", tag) else "HEAD"
    return git(
        "describe",
        "--tags",
        "--abbrev=0",
        "--match",
        "v[0-9]*",
        "--match",
        "[0-9]*",
        revision,
    )


def highlights(tag: str, previous: str, changelog: Path) -> list[str]:
    title, bullets = section(tag, changelog)
    if not bullets:
        end = tag if git("tag", "--list", tag) else "HEAD"
        revision = f"{previous}..{end}" if previous else end
        for subject in git("log", "--no-merges", "--format=%s", revision).splitlines():
            match = re.match(r"^(?:feat|fix|perf)(?:\([^)]*\))?!?:\s*(.+)", subject)
            if match:
                summary = match[1]
                bullets.append("- " + summary[0].upper() + summary[1:])
                if len(bullets) == 8:
                    break
    return ([f"### {title}", ""] if title else []) + (
        bullets or ["See the full change history below."]
    )


def generate(
    tag: str, repository: str, source: Path, output: Path, changelog: Path = CHANGELOG
) -> Path:
    if not re.fullmatch(r"v?\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?", tag):
        raise ValueError(f"Expected a release version, got {tag!r}")
    base = f"https://github.com/{repository}"
    download = f"{base}/releases/download/{quote(tag)}/"
    previous = previous_tag(tag)
    compare = (
        f"compare/{quote(previous)}...{quote(tag)}"
        if previous
        else f"commits/{quote(tag)}"
    )
    files = {p.name: p for p in source.iterdir() if p.is_file()}
    setup = "speech-translate-windows-x64-setup.exe"
    packages = [setup]
    platforms = []
    for label, archive, target in PLATFORMS:
        portable = "speech-translate-" + archive
        wheels = [
            n
            for n in files
            if n.startswith("speech_translate-")
            and n.endswith(f"-py3-none-{target}.whl")
        ]
        if len(wheels) != 1:
            raise ValueError(f"Expected one {target} wheel, found {len(wheels)}")
        packages.extend([portable, wheels[0]])
        platforms.append((label, portable, wheels[0]))
    runtime_packs = sorted(
        name
        for engine in ("st-qwen3-asr", "st-candle-whisper", "st-kyutai")
        for platform in ("windows-x86_64", "linux-x86_64", "macos-aarch64")
        if (name := f"runtime-{engine}-{platform}.zip") in files
    )
    packages.extend(runtime_packs)
    for name in packages:
        if name not in files or not files[name].stat().st_size:
            raise ValueError(f"Missing or empty release asset {name}")

    # Stage only expected files. Never upload the draft body as a release asset.
    assets = output / "assets"
    assets.mkdir(parents=True)
    digests = {}
    for name in packages + ["changelog.txt"]:
        path = assets / name
        shutil.copyfile(changelog if name == "changelog.txt" else files[name], path)
        with path.open("rb") as stream:
            digests[name] = hashlib.file_digest(stream, "sha256").hexdigest()
    (assets / "SHA256SUMS.txt").write_text(
        "".join(f"{digest}  {name}\n" for name, digest in digests.items()),
        encoding="utf-8",
    )

    def link(label: str, name: str) -> str:
        size = (assets / name).stat().st_size / 1_048_576
        return f"[{label} ({size:.1f} MiB)]({download}{quote(name)})"

    lines = [
        f"## What's new in {tag}",
        "",
        *highlights(tag, previous, changelog),
        "",
        "<!-- end-highlights -->",
        "",
        (
            f"[Full change history]({base}/{compare}) · [Changelog]({download}changelog.txt) · "
            f"[SHA-256 checksums]({download}SHA256SUMS.txt)"
        ),
        "",
        "## Downloads and quick install",
        "",
        (
            "Choose the installer or portable archive, or use a Python tool manager with Python 3.9+. "
            "The wheels contain the native desktop app, CLI, worker and media tools."
        ),
        "",
        (
            "Use **pipx** to install both commands, then run `speech-translate`. "
            "Use **uvx** to launch on demand. For a persistent uv install, replace `pipx install` with `uv tool install`."
        ),
        "",
    ]
    for label, portable, wheel in platforms:
        links = [link("Portable", portable), link("Python wheel", wheel)]
        if label == "Windows x64":
            links.insert(0, link("Setup with in-app upgrades", setup))
        url = download + quote(wheel) + "#sha256=" + digests[wheel]
        lines.extend(
            [
                f"### {label}",
                "",
                " · ".join(links),
                "",
                "```sh",
                f'pipx install "{url}"',
                f'uvx --from "{url}" speech-translate',
                "```",
                "",
            ]
        )
    lines.extend(
        [
            "### Install from source with Cargo",
            "",
            "Requires stable Rust, platform build dependencies, and FFmpeg and ffprobe on PATH for media features.",
            "",
            "```sh",
            f"cargo install --locked --git {base}.git --tag {tag} st-app st-cli st-worker",
            "speech-translate",
            "```",
            "",
        ]
    )
    if runtime_packs:
        lines.extend([
            "### Optional speech runtimes", "",
            "Choose an engine in **Settings → Speech & ASR** and click **Install**. Model weights download separately.", "",
        ])
        lines.extend("- " + link(name, name) for name in runtime_packs)
        lines.append("")
    notes = output / "release-notes.md"
    notes.write_text("\n".join(lines), encoding="utf-8")
    return notes


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("repository")
    parser.add_argument("artifacts", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    print(generate(args.tag, args.repository, args.artifacts, args.output))

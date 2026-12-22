"""Run with python -B -m unittest discover -s scripts (Python 3.11+)."""

import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import generate_release_notes as notes


class ReleaseNotesTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.dist = self.root / "dist"
        self.dist.mkdir()
        self.changelog = self.root / "changelog.txt"
        self.changelog.write_text(
            "[V2.1.0 Stable]\n- Stable only\n"
            "[V2.1.0-beta.1 Preview]\n- Preview only\n"
            "[V1.3.10 Legacy]\n- Legacy only\n",
            encoding="utf-8",
        )
        names = ["speech-translate-windows-x64-setup.exe"]
        for _, archive, target in notes.PLATFORMS:
            names.extend(
                [
                    f"speech-translate-{archive}",
                    f"speech_translate-2.1.0b1-py3-none-{target}.whl",
                ]
            )
        for name in names:
            (self.dist / name).write_bytes(name.encode())

    def generate(self):
        with patch.object(notes, "previous_tag", return_value="1.3.10"):
            return notes.generate(
                "v2.1.0-beta.1",
                "owner/repo",
                self.dist,
                self.root / "release-assets",
                self.changelog,
            )

    def test_draft_includes_verified_downloads_and_only_matching_highlights(self):
        output = self.generate()
        body = output.read_text(encoding="utf-8")
        self.assertIn("### Preview\n\n- Preview only", body)
        self.assertNotIn("Stable only", body)
        self.assertNotIn("Legacy only", body)
        self.assertIn("compare/1.3.10...v2.1.0-beta.1", body)
        self.assertIn("--tag v2.1.0-beta.1 st-app st-cli st-worker", body)
        self.assertEqual(body.count("pipx install "), 3)
        self.assertEqual(body.count("uvx --from "), 3)
        assets = output.parent / "assets"
        self.assertEqual(
            (assets / "changelog.txt").read_bytes(), self.changelog.read_bytes()
        )
        self.assertFalse((assets / output.name).exists())
        sums = (assets / "SHA256SUMS.txt").read_text().splitlines()
        self.assertEqual(len(sums), 8)
        for line in sums:
            digest, name = line.split("  ")
            self.assertEqual(
                hashlib.sha256((assets / name).read_bytes()).hexdigest(), digest
            )
            self.assertIn("/releases/download/v2.1.0-beta.1/" + name, body)
            if name.endswith(".whl"):
                self.assertEqual(body.count(f"{name}#sha256={digest}"), 2)

    def test_runtime_packs_are_allowlisted_and_checksummed(self):
        name = "runtime-st-kyutai-windows-x86_64.zip"
        (self.dist / name).write_bytes(b"fixture")
        (self.dist / "runtime-unexpected.zip").write_bytes(b"ignored")
        output = self.generate()
        assets = output.parent / "assets"
        self.assertEqual((assets / name).read_bytes(), b"fixture")
        self.assertFalse((assets / "runtime-unexpected.zip").exists())
        self.assertIn(name, (assets / "SHA256SUMS.txt").read_text())
        self.assertIn(name, output.read_text(encoding="utf-8"))

    def test_legacy_version_and_git_fallback(self):
        self.assertEqual(
            notes.section("1.3.10", self.changelog), ("Legacy", ["- Legacy only"])
        )
        with patch.object(
            notes,
            "git",
            side_effect=["v2.2.0", "docs: Edit readme\nfix(ui): improve contrast"],
        ):
            self.assertEqual(
                notes.highlights("v2.2.0", "1.3.10", self.changelog),
                ["- Improve contrast"],
            )

    def test_incomplete_release_fails_before_staging(self):
        next(self.dist.glob("*.whl")).unlink()
        with self.assertRaisesRegex(ValueError, "wheel"):
            self.generate()
        self.assertFalse((self.root / "release-assets").exists())

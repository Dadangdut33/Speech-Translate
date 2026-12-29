"""Offline checks for local packaging. No network, compilers, or real dist files."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import call, patch

import build_local as local


class LocalBuildTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.enterContext(patch.object(local, "ROOT", self.root))
        self.run_step = self.enterContext(patch.object(local, "run"))
        self.enterContext(patch("builtins.print"))

    def test_missing_dependencies_are_installed_privately_and_reused(self):
        env = self.root / "target/wheel-venv"
        python = env / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        with patch.object(local.subprocess, "run") as probe:
            probe.side_effect = [subprocess.CompletedProcess([], code) for code in (1, 0, 1, 0)]
            self.assertEqual(local.wheel_python(), str(python))
            python.parent.mkdir(parents=True)
            python.touch()
            self.assertEqual(local.wheel_python(), str(python))
        self.assertEqual(self.run_step.call_args_list, [
            call([sys.executable, "-m", "venv", str(env)]),
            call([str(python), "-m", "pip", "install", "wheel==0.48.0", "packaging>=24"]),
        ])

    def test_equipped_python_needs_no_install(self):
        with patch.object(local.subprocess, "run", return_value=subprocess.CompletedProcess([], 0)):
            self.assertEqual(local.wheel_python(), sys.executable)
        self.run_step.assert_not_called()

    def release(self, *args):
        with patch.object(sys, "argv", ["build_local.py", "release", "--version", "2.0.0", *args]):
            local.main()

    def test_missing_venv_reports_recovery_steps_before_cargo(self):
        self.run_step.side_effect = subprocess.CalledProcessError(1, ["python", "-m", "venv"])
        with (
            patch.object(local, "detect_target", return_value=("linux-x64", "linux_x86_64", "")),
            patch.object(local.subprocess, "run", return_value=subprocess.CompletedProcess([], 1)),
            self.assertRaisesRegex(SystemExit, "venv.*pip install.*Omit --wheel"),
        ):
            self.release("--wheel")
        self.run_step.assert_called_once()

    def test_missing_installer_stops_before_wheel_setup(self):
        with (
            patch.object(local, "sys", platform="win32"),
            patch.object(local, "find_iscc", return_value=None),
            patch.object(local, "wheel_python") as python,
            self.assertRaisesRegex(SystemExit, "ISCC.exe"),
        ):
            self.release("--wheel", "--installer")
        python.assert_not_called()
        self.run_step.assert_not_called()

    def test_unavailable_media_toolchain_stops_before_cargo(self):
        with (
            patch.object(local, "wheel_python", return_value="wheel-python"),
            patch.object(local, "detect_target", return_value=("linux-x64", "linux_x86_64", "")),
            patch.object(local, "bundle_media_tools", side_effect=SystemExit("missing tools")),
            self.assertRaisesRegex(SystemExit, "missing tools"),
        ):
            self.release("--wheel")
        self.run_step.assert_not_called()

    def test_archive_skips_wheel_setup_and_wheel_repairs_incomplete_media_once(self):
        stage = self.root / "dist/speech-translate-linux-x64"
        media = stage / "media-tools"
        media.mkdir(parents=True)
        (media / "ffmpeg").touch()
        (self.root / "assets").mkdir()
        (self.root / "LICENSE").touch()
        release = self.root / "target/release"
        release.mkdir(parents=True)
        for binary in ("speech-translate", "st-worker", "stctl", "st-kyutai",
                       "st-kyutai-cuda", "LICENSE-Kyutai.txt"):
            (release / binary).touch()
        self.enterContext(patch.object(local, "detect_target", return_value=("linux-x64", "linux_x86_64", "")))
        self.enterContext(patch.object(local, "use_cuda", return_value=True))
        self.enterContext(patch.object(local, "build_workers"))
        python = self.enterContext(patch.object(local, "wheel_python", return_value="wheel-python"))
        bundle = self.enterContext(patch.object(
            local, "bundle_media_tools", side_effect=lambda stage: (stage / "media-tools/ffprobe").touch()
        ))
        self.release("--skip-cargo", "--zip")
        python.assert_not_called()
        bundle.assert_not_called()
        for _ in range(2):
            self.release("--skip-cargo", "--wheel")
        bundle.assert_called_once_with(stage)
        self.assertEqual(self.run_step.call_count, 2)
        self.assertEqual(self.run_step.call_args.args[0][0], "wheel-python")

    def test_windows_uses_ucrt64_shell_instead_of_system_bash(self):
        msys = self.root / "Custom MSYS"
        for exe in ("usr/bin/bash.exe", "ucrt64/bin/gcc.exe", "usr/bin/make.exe"):
            path = msys / exe
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()
        # Only the build helper should see Windows. shutil needs the real host platform.
        with (
            patch.object(local, "sys", platform="win32"),
            patch.object(local.shutil, "which", return_value=None),
            patch.dict(os.environ, MSYS2_ROOT=str(msys)),
        ):
            local.bundle_media_tools(self.root / "dist/portable")
        command = self.run_step.call_args.args[0]
        self.assertEqual(command[0], str(msys / "usr/bin/bash.exe"))
        self.assertEqual(command[-1], "dist/portable")
        self.assertEqual(self.run_step.call_args.kwargs["env"]["MSYSTEM"], "UCRT64")


if __name__ == "__main__":
    unittest.main()

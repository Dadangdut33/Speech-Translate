"""Offline regression tests for the local Kyutai workers."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import build_local
import kyutai_toolchain as tools


class KyutaiPackagingTests(unittest.TestCase):
    def test_worker_defaults_and_explicit_cpu_only(self):
        from argparse import Namespace
        args = Namespace(cuda=False, cpu_only=False)
        with patch.object(build_local.platform, "machine", return_value="AMD64"):
            for system in ("win32", "linux", "darwin"):
                with patch.object(build_local.sys, "platform", system):
                    self.assertEqual(build_local.use_cuda(args), system != "darwin")
                    args.cpu_only = True
                    self.assertFalse(build_local.use_cuda(args))
                    args.cpu_only = False

    def test_offline_cache_merges_components_and_rejects_modified_archives(self):
        with tempfile.TemporaryDirectory() as temp:
            cache = Path(temp)
            target = "windows-x86_64"
            manifest = {}
            for component in tools.COMPONENTS:
                file = cache / (component + ".zip")
                with zipfile.ZipFile(file, "w") as archive:
                    archive.writestr(f"root/bin/{component}", component)
                manifest[component] = {target: {
                    "relative_path": file.name,
                    "sha256": hashlib.sha256(file.read_bytes()).hexdigest(),
                }}
            data = json.dumps(manifest).encode()
            (cache / tools.MANIFEST).write_bytes(data)
            with patch.object(tools, "MANIFEST_SHA256", hashlib.sha256(data).hexdigest()), \
                 patch.object(tools.urllib.request, "urlopen") as urlopen:
                root = tools.private_cuda(cache, target)
                for component in tools.COMPONENTS:
                    self.assertEqual((root / "bin" / component).read_text(), component)
                tools.private_cuda(cache, target)
                urlopen.assert_not_called()
                from io import BytesIO
                urlopen.return_value = BytesIO(b"corrupt")
                with self.assertRaisesRegex(SystemExit, "Checksum mismatch"):
                    tools.verified_download(cache, "bad.zip", "0" * 64)
                self.assertFalse((cache / "bad.zip").exists())


if __name__ == "__main__":
    unittest.main()

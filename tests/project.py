"""Exercise the local dispatch and packaging rules without SSH or a GPU."""
from hashlib import sha256
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import unittest
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
package = runpy.run_path(str(ROOT / "tools/package-windows.py"))["package"]


class Project(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="build test ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / "tools").mkdir()
        shutil.copy(ROOT / "project", self.root)
        shutil.copy(ROOT / "tools/build.sh", self.root / "tools")
        (self.root / "assets").mkdir()

    def reject(self, *args):
        result = subprocess.run([self.root / "project", *args], cwd=self.root,
                                env={**os.environ, "CARGO_TARGET_DIR": "output dir"},
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertFalse((self.root / "output dir").exists())
        return result.stderr

    def test_invalid_target_is_rejected_before_build(self):
        self.reject("package", "windows", "igarape")
        self.reject("build", "mac", "specimen", "unexpected")
        self.reject("gpu", "core")

    def test_missing_or_unexpanded_assets_stop_packaging(self):
        self.assertIn("asase_concrete.png", self.reject("package", "mac", "asase"))
        path = self.root / "assets/asase_cuticle.png"
        path.write_text("version https://git-lfs.github.com/spec/v1\noid sha256:" + "0" * 64)
        self.assertIn("git lfs pull", self.reject("package", "windows", "specimen"))

    def test_zip_is_specific_to_one_app_and_never_replaced(self):
        (self.root / "private.log").write_text("not for distribution")
        for app in ("Asase", "Specimen"):
            exe = self.root / (app.lower() + ".exe")
            exe.write_bytes(b"MZ" + app.encode())
            package(exe, self.root)
            archive = self.root / f"{app}-windows-x64.zip"
            with ZipFile(archive) as z:
                self.assertEqual(z.namelist(), [app + ".exe", "README.md"])
                self.assertEqual(z.read(app + ".exe"), exe.read_bytes())
                self.assertIn(app + ".exe", z.read("README.md").decode())
            with self.assertRaises(FileExistsError):
                package(exe, self.root)
            digest = sha256(archive.read_bytes()).hexdigest()
            self.assertEqual(Path(str(archive) + ".sha256").read_text(), f"{digest}  {archive.name}\n")


if __name__ == "__main__":
    unittest.main()

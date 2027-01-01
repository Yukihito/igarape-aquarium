"""Offline checks. Never access an actual volume or SSH server."""
from pathlib import Path
import os
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[1]
g = runpy.run_path(str(ROOT / "tools/gallery/gallery.py"))["main"].__globals__
t = g["transfer"]["download"].__globals__


class GalleryTests(unittest.TestCase):
    def setUp(self):
        old = Path.cwd()
        tmp = self.enterContext(tempfile.TemporaryDirectory())
        os.chdir(tmp)
        self.addCleanup(os.chdir, old)
        for p in (g["HOME"], g["MEDIA"], g["DB"]):
            p.mkdir()
        self.das = Path("disk")
        self.enterContext(patch.dict(g, DAS=self.das))
        self.block = self.enterContext(patch.object(subprocess, "run", side_effect=AssertionError("unexpected command")))
        self.path = Path("test.png")
        self.path.write_bytes(b"original")
        self.item = dict(name="test.png", local="test.png", size=8, sha256=g["digest"](self.path))
        self.record = dict(id="local", title="</script>", group="GPU", labels=["sample"],
                           date="2027-01-01", files=[self.item])
        g["save"](self.record)

    def test_velocity_fields(self):
        path = "experiments/Flume-run/steady.uv"
        self.assertTrue(t["remote"](path).endswith(path))
        for bad in ("../steady.uv", "steady.uv.exe", "steady.uv/../a.uv"):
            with self.assertRaises(ValueError):
                t["remote"]("experiments/Flume-run/" + bad)

    def test_offline(self):
        g["build"]()
        self.assertIn(r"\u003c/script>", Path("Gallery/index.html").read_text())
        with self.assertRaises(ValueError):
            g["sync"]()
        self.assertFalse(self.das.exists())
        self.assertNotIn("das", g["read"]("local")["files"][0])

    def test_sync_restore_and_collision(self):
        self.das.mkdir()
        with patch.dict(g, volume=lambda: self.das), patch.object(Path, "is_mount", return_value=True):
            g["sync"]()
            g["sync"]()
            self.assertEqual(len(list(self.das.glob("gallery/*.json"))), 1)
            dest = self.das / g["read"]("local")["files"][0]["das"]
            self.assertEqual(dest.read_bytes(), b"original")
            g["restore"](SimpleNamespace(id="local", source="das"))
            copy = Path("Gallery/originals/local/01-test.png")
            self.assertEqual(copy.read_bytes(), b"original")
            copy.write_bytes(b"userfile")
            with self.assertRaises(ValueError):
                g["restore"](SimpleNamespace(id="local", source="das"))
            self.assertEqual(copy.read_bytes(), b"userfile")
            g["save"](self.record)
            dest.write_bytes(b"tampered")
            with self.assertRaises(ValueError):
                g["sync"]()
            self.assertNotIn("das", g["read"]("local")["files"][0])

    def test_missing_volume_during_sync(self):
        # The drive disappeared between checking its identity and copying.
        with patch.dict(g, volume=lambda: self.das), self.assertRaises(FileNotFoundError):
            g["sync"]()
        self.assertFalse(self.das.exists())

    def test_changed_source(self):
        self.path.write_bytes(b"modified")
        with patch.dict(g, volume=lambda: self.das), self.assertRaises(ValueError):
            g["sync"]()
        self.assertFalse(self.das.exists())

    def test_path_guards(self):
        Path("link").symlink_to(self.path)
        for name in ["link", "../file", "/tmp/out"]:
            with self.assertRaises(ValueError):
                g["safe"](Path("."), name)
        for value in ["../test", "other/job/file.png", "experiments/x/../../secret.txt",
                      "experiments/x/name.exe", "experiments/x/a'\n.png"]:
            with self.assertRaises(ValueError):
                t["remote"](value)

    def test_selective_transfer(self):
        name = "experiments/Asase7-demo-matched/win1-wind/0001.png"
        part = Path(self.item["sha256"] + ".part")
        part.write_bytes(b"ori")
        with patch.dict(t, sftp=lambda folder, cmds: self.assertIn("reget /D:/Igarape/"+name, cmds[0])):
            with self.assertRaises(ValueError):
                t["download"](Path("."), [(name, self.item)])
        self.assertEqual(part.read_bytes(), b"ori")
        part.write_bytes(b"original")
        t["download"](Path("."), [(name, self.item)])
        part.write_bytes(b"tampered")
        with self.assertRaises(ValueError):
            t["download"](Path("."), [(name, self.item)])


if __name__ == "__main__":
    unittest.main()

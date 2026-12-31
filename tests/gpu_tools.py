"""Offline checks for the porting tools. Run with python3 -I -S -B tests/gpu_tools.py."""
import runpy
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
report = runpy.run_path(str(ROOT / "tools/gpu/asase-report.py"))
checks = report["results"]
shaders = runpy.run_path(str(ROOT / "native/windows/shaders.py"))
layout = shaders["layout"]
resources = shaders["r"]


class BindingLayout(unittest.TestCase):
    def setUp(self):
        self.registers = layout.inventory(resources.VIEWS)
        self.slots = list(resources.HEAP)

    def test_draw_ranges_and_heap(self):
        # Snapshot of the port's independently verified root signature.
        self.assertEqual(layout.ranges(resources.TABLES["street"], self.registers),
                         [["SRV", 0, 31, 0], ["SRV", 37, 4, 31], ["SRV", 42, 3, 35]])
        self.assertEqual(layout.ranges(resources.TABLES["samples"], self.registers),
                         [["SRV", 35, 2, 0], ["UAV", 0, 2, 2]])
        self.assertEqual(len(self.slots), 132)
        self.assertEqual(self.slots[31:35], ["membraneMap", "printMap", "cloudField", "probes"])
        self.assertNotIn("marks", self.slots)
        self.assertNotIn("eye", self.slots)

    def test_duplicate_and_incompatible_views(self):
        for bad in [("pigment", "t99", "Texture2D", "duplicate name"),
                    ("another", "t37", "Texture3D", "duplicate register"),
                    ("another", "t99", "RWTexture2D<float>", "wrong access")]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                layout.inventory(resources.VIEWS + (bad,))

    def test_writes_alias_only_across_signatures(self):
        layout.validate(self.registers, self.slots, resources.TABLES, resources.ROOTS)
        # gridOut, sceneOut and historyBuffer intentionally reuse u0.
        self.registers["curvatureOut"] = self.registers["gridOut"]
        with self.assertRaisesRegex(ValueError, "Duplicate register u0 in wind"):
            layout.validate(self.registers, self.slots, resources.TABLES, resources.ROOTS)

    def test_missing_and_displaced_views(self):
        with self.assertRaisesRegex(ValueError, "Missing binding probes"):
            layout.validate({k: v for k, v in self.registers.items() if k != "probes"},
                            self.slots, resources.TABLES, resources.ROOTS)
        last = len(self.slots) - 1 - self.slots[::-1].index("detailSrc")
        self.slots[last], self.slots[last-1] = self.slots[last-1], self.slots[last]
        with self.assertRaisesRegex(ValueError, "Non-contiguous table tileInput"):
            layout.validate(self.registers, self.slots, resources.TABLES, resources.ROOTS)

    def test_repeated_views_cannot_go_missing(self):
        for name in ("src", "gridOut", "mirrorSource", "domeOut"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                incomplete = self.slots.copy()
                incomplete.remove(name)
                layout.validate(self.registers, incomplete, resources.TABLES, resources.ROOTS)

    def test_table_follows_a_register_move(self):
        self.registers["probes"] = "t50"
        bindings = layout.ranges(resources.TABLES["street"], self.registers)
        self.assertIn(["SRV", 50, 1, 34], bindings)
        self.assertEqual(bindings[-1], ["SRV", 42, 3, 35])

    def test_no_manual_shader_registers(self):
        for path in (ROOT / "native/windows").glob("*.hlsl"):
            self.assertNotRegex(path.read_text(), r"\bregister\s*\(", path.name)


class GpuTools(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_declarations(self):
        source = "\n".join((ROOT / "native" / name).read_text()
                           for name in ("gpu.h", "scene.h", "windows/packets.h"))
        registers = layout.inventory(resources.VIEWS)
        model, street = shaders["declarations"](source, registers)
        self.assertIn("float4 probes[AquaCrawlers][AquaProbes][AquaProbeNodes];", model)
        self.assertIn("AquaPose poses[AquaShorePoses];", model)
        self.assertIn("AquaWaves steps;", street)
        self.assertIn("AquaPlume plumes[AquaSiltCapacity];", street)
        with self.assertRaises(ValueError):
            shaders["declarations"](source.replace("AquaPose poses", "AquaPose *poses"), registers)

    def test_shader_slots(self):
        assemble = shaders["assemble"]
        for template, groups in [
            ("// @A\n", []),
            ("// @A\n// @A\n", [{"A": "x"}]),
            ("// @A\n", [{"A": "x"}, {"A": "y"}]),
            ("// @AB\n", [{"A": "x"}]),
        ]:
            with self.assertRaisesRegex(ValueError, "shader slot"):
                assemble(template, *groups)

    def test_windows_shader_generation(self):
        shaders["generate"](self.root)
        report = (self.root / "gpu_bindings.tsv").read_text().splitlines()
        self.assertEqual(len(report), 1 + len(resources.VIEWS))
        self.assertIn("membraneMap\tt37\tTexture2D\t31\tFin transmission", report)
        street = (self.root / "scenery.hlsl").read_text()
        self.assertNotIn("// @", street)
        # Hardware stages call the shared model. The generator must not
        # introduce a second copy derived from the Metal entry points.
        for name in ("cloudNoise", "plantResponse", "windPacket", "windWaves", "contactWaves"):
            self.assertIn(name + "(", street)
            self.assertNotRegex(street, r"(?m)^\w+ " + name + r"\(")

    def test_revisions(self):
        self.assertIsNone(report["revisions"](self.root, "matched"))
        for name in ("mac", "windows"):
            folder = self.root / (name + "-matched")
            folder.mkdir()
            (folder / "revision").write_text(name)
        with self.assertRaisesRegex(ValueError, "Mixed revisions"):
            report["revisions"](self.root, "matched")

    def test_replay_integrity(self):
        folder = self.root
        (folder / "device.txt").write_text("2304x1296 / MSAA 2 / mirror 4 / test")
        (folder / "input.scene").write_text("asase 0 0 1 1\n1 mark\n")
        log = folder / "frames.csv"
        log.write_text("tick,warmup,gpu_ms\n0,1,9\n1,0,2\n")
        self.assertEqual(checks["sequence"](folder)[2], ["0001.png"])
        for bad in ("1,1,2", "2,0,2", "1,0,nan", "1,0,inf", ""):
            log.write_text("tick,warmup,gpu_ms\n0,1,9\n" + bad)
            with self.assertRaisesRegex(ValueError, "Bad frame"):
                checks["sequence"](folder)

    def test_gpu_timing_columns(self):
        path = self.root / "stages.csv"
        frames = [{"tick": "0", "gpu_ms": "3"}]
        path.write_text("passes,street,bake,film\nflow,begin,imports,\npasses,1,0,2\n")
        self.assertEqual(checks["timing_rows"](path, frames), [{"street": 1, "bake": 0, "film": 2}])
        for bad in ("passes,1,2", "passes,1,0,2,0", "passes,1,-1,3", "passes,1,0,nan",
                    "passes,1,0,1", "passes,1,0,2\npasses,1,0,2", ""):
            path.write_text("passes,street,bake,film\n" + bad)
            with self.assertRaises(ValueError):
                checks["timing_rows"](path, frames)
        path.write_text("passes,street,street,film\npasses,0,1,2\n")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            checks["timing_rows"](path, frames)

    def test_motion(self):
        a, b = self.root / "a", self.root / "b"
        for folder in (a, b):
            folder.mkdir()
            (folder / "selection.csv").write_text("tick,mode,subject\n0,orbit,\n")
            (folder / "camera.csv").write_text("tick,time,x,y,z,forward_x,forward_y,forward_z\n0,0,1,2,3,0,1,0\n")
            (folder / "contact.csv").write_text("tick,tap_time,steps,escaping,prints\n0,,0,0,0\n")
            (folder / "pose.csv").write_text("tick,id,x,y,z,attitude_x,attitude_y,attitude_z\n" +
                                             "".join(f"0,{i},1,2,3,0,1,0\n" for i in range(51)))
        self.assertEqual(checks["compare"](a, b, 1)["prey"], 0)
        pose = b / "pose.csv"
        pose.write_text(pose.read_text().replace("0,50,1,", "0,50,1.001,"))
        with self.assertRaisesRegex(ValueError, "prey"):
            checks["compare"](a, b, 1)


if __name__ == "__main__":
    unittest.main()
